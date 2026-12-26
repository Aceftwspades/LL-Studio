//! `ll-cli mandala`: a layered spaced mandala (M2a acceptance piece: 7
//! layers at 260 mm). The recipe sets each layer's bands; the engine
//! evaluates and checks every layer; export nests the layers and spacers onto
//! stock-sized sheets, front layer first, one file per sheet.

use crate::piece::{Rules, describe_filled, um};
use ll_engine::byo::DrawnLayer;
use ll_engine::export::{NestBlocked, PartKind};
use ll_engine::key::Lod;
use ll_engine::pipeline::Evaluator;
use ll_engine::stock::{Stock, here, walls};
use ll_export::svg::write::{Document, mm};
use ll_gen::recipe::{Wood, mandala_piece};
use ll_gen::style::Style;
use ll_io::svg_layers::{self, Dpi, How};
use ll_model::issue::{IssueCode, IssueId, Severity};
use ll_model::project::{LayerRole, Outline, Piece};
use ll_model::words::count;
use std::collections::{BTreeMap, BTreeSet};

/// Command options (µm).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Options {
    pub(crate) layers: u32,
    pub(crate) diameter: i32,
    pub(crate) spacers_high: u32,
    pub(crate) thickness: i32,
    /// Stock sheet size (default 12″ × 12″).
    pub(crate) stock: (i32, i32),
    pub(crate) rules: Rules,
    /// `lace` (web laces) or `vortex` (rotating polygon frames).
    pub(crate) vortex: bool,
    /// `aligned`: webs with shared straight spokes, made for gluing.
    pub(crate) aligned: bool,
    /// `rosette`: banded rosettes (the band composer).
    pub(crate) rosette: bool,
    /// `islamic`: Hankin star lace layers.
    pub(crate) islamic: bool,
    /// `voronoi`: organic Voronoi lace layers.
    pub(crate) voronoi: bool,
    /// `--style sunflower`: Voronoi cells on a sunflower's spiral.
    pub(crate) sunflower: bool,
    /// `--style guilloche`: rosette layers with crossing curve bands.
    pub(crate) guilloche: bool,
    /// `--style apollonian`: circle packings, a gasket at the back.
    pub(crate) apollonian: bool,
    /// `--style doyle`: one Doyle spiral on every layer, its circles stepping
    /// down into bowls.
    pub(crate) doyle: bool,
    /// `--style bokeh`: discs of mixed sizes, larger toward the front.
    pub(crate) bokeh: bool,
    /// `--style kumiko` (`--kumiko NAME`): the pattern on the front, its
    /// frame alone behind.
    pub(crate) kumiko: Option<ll_gen::kumiko::Pattern>,
    /// `--style moire` (`--moire FORM`): gratings offset layer to layer.
    pub(crate) moire: Option<ll_gen::moire::Form>,
    /// `--style fractal` (`--fractal KIND`): the finest level in front, each
    /// layer behind it coarser.
    pub(crate) fractal: Option<ll_gen::fractal::Kind>,
    /// `--style opart`: two complementary bulged checkerboards.
    pub(crate) opart: bool,
    /// `--style julia` (`--julia C`): a tunnel of escape-time windows down
    /// onto a Julia set; c as a preset's name or "x,y".
    pub(crate) julia: Option<String>,
    /// `--style chladni`: a Chladni figure per layer, coarse to fine.
    pub(crate) chladni: bool,
    /// `--style shape` (`--shape EXPR`): an SDF shape's iso-level windows,
    /// growing toward the front (None inside = the default shape).
    pub(crate) shape: Option<Option<String>>,
    /// `--folk NAME`: a folk paper-cut preset, as a shape tunnel.
    pub(crate) folk: Option<String>,
    /// `--style ripple` (`--sources K`): interference crests cut to a level
    /// per layer.
    pub(crate) ripple: Option<u32>,
    /// `--style landscape`: a scene of ridges under seeded skylines.
    pub(crate) landscape: bool,
    /// `--style maze`: theta mazes, coarse in front of fine.
    pub(crate) maze: bool,
    /// `--style quasicrystal`: de Bruijn's rhomb tiling, its tiles sunk to
    /// different depths.
    pub(crate) multigrid: bool,
    /// `--style reaction` (`--reaction PRESET`): a grown Turing pattern.
    pub(crate) reaction: Option<ll_gen::reaction::Preset>,
    /// `--style lsystem` (`--lsystem PRESET`): wreaths of grown plants.
    pub(crate) lsystem: Option<ll_gen::lsystem::Preset>,
    /// `--style knot`: Turk's-head knots, interlaced.
    pub(crate) knot: bool,
    /// `--style tracery`: Gothic rose windows.
    pub(crate) tracery: bool,
    /// `--style deco`: art deco sunbursts.
    pub(crate) deco: bool,
    /// `--style hyperbolic`: {p, q} tilings of the Poincaré disc.
    pub(crate) hyperbolic: bool,
    /// `--print-layer N[=FILAMENT]`: layers printed as plates instead of
    /// cut (layer number, 1 = back, 0 = the front; the filament's name).
    pub(crate) print_layers: Vec<(usize, Option<String>)>,
    /// `--gcode [S_MAX]`: also write each sheet as GRBL G-code, powers
    /// scaled to the controller's `$30` (default 1000).
    pub(crate) gcode: Option<u32>,
    /// `--lbrn2 [TEMPLATE.lbrn2]`: also write each sheet as a LightBurn
    /// project (`Some(None)`: seed settings; `Some(Some(text))`: the
    /// saved template's layer settings).
    pub(crate) lbrn2: Option<Option<String>>,
    /// `--relief`: the layers as one printed colour relief, too.
    pub(crate) relief: bool,
    /// `--texture`: an engrave texture on the back layer.
    pub(crate) texture: Option<ll_gen::texture::Kind>,
    /// `--texture-tone`: where the texture is dark.
    pub(crate) texture_tone: ll_gen::texture::Tone,
    /// `--dem FILE.asc`: real ground for the topographic relief (a
    /// heightmap's text).
    pub(crate) dem: Option<String>,
    /// `--subject FILE`: the photo's subject (a mask: white the subject),
    /// brought forward.
    pub(crate) subject: Option<String>,
    /// `--subject-at U,V` and `--subject-not U,V`: clicks on the photo
    /// (in ten-thousandths across and down) picking its subject with the
    /// segmentation model, `true` for the subject.
    pub(crate) subject_clicks: Vec<(u16, u16, bool)>,
    /// `--subject-auto`: the segmentation model's first guess at the
    /// subject, from what's nearest.
    pub(crate) subject_auto: bool,
    /// `--photo FILE`: a photo stack (the photo's brightness; PNG or JPEG).
    pub(crate) photo: Option<String>,
    /// The `--photo` file's path (for `--depth-planes`, which reads its colours).
    pub(crate) photo_path: Option<String>,
    /// `--depth-planes [MODEL]`: depth planes, the model file if given.
    pub(crate) depth: Option<Option<String>>,
    /// The photo's estimated depth (encoded heights, near 1), made from
    /// `--depth-planes` once the options are read.
    pub(crate) depth_map: Option<String>,
    /// `--style topo`: a glued topographic relief.
    pub(crate) topo: bool,
    /// `--style kolam`: single-line kolams.
    pub(crate) kolam: bool,
    /// `--style regionfill`: region fills.
    pub(crate) regionfill: bool,
    /// `--style isohedral`: isohedral tessellations.
    pub(crate) isohedral: bool,
    /// `--style growth`: leaf venations grown in from the rim.
    pub(crate) growth: bool,
    /// `--faceted`: a landscape's ridges straight-sided.
    pub(crate) faceted: bool,
    /// `--seed N`: a landscape's skylines.
    pub(crate) seed: u64,
    /// `--sky`: what's in a landscape's sky, if it's said.
    pub(crate) sky: Option<ll_gen::recipe::Sky>,
    /// `--no-trees`: a landscape's ridges bare.
    pub(crate) no_trees: bool,
    /// `--trees`: what trees stand on them otherwise.
    pub(crate) trees: Option<ll_gen::landscape::Growth>,
    /// Glued flat (with registration pins) instead of spaced.
    pub(crate) glued: bool,
    /// Outline fence rings (glued).
    pub(crate) fence: bool,
    /// Micro-tabs in the outlines behind the front.
    pub(crate) tabs: bool,
    /// Stain plan preset (`tunnel`, `ombre`, `alternate`), if any.
    pub(crate) finish: Option<String>,
    /// A rounded-rectangle outline (width, height, corner radius), µm;
    /// `None` = round (`--diameter`).
    pub(crate) rect: Option<(i32, i32, i32)>,
    /// A silhouette from an SVG: (vertices, width, height, frame), µm.
    pub(crate) silhouette: Option<crate::piece::Silhouette>,
    /// `--fill`: a rectangle's pattern runs to a frame this wide, µm.
    pub(crate) fill: Option<i32>,
    /// `--import FILE…`: bring-your-own layers (PLAN M6), back first: each
    /// layer's name and rings (µm, as drawn); and what the reading said.
    pub(crate) import: Option<Drawn>,
    /// `--replace-frame`, `--bridge`: how the drawing is made.
    pub(crate) import_opts: ll_engine::byo::Opts,
    /// `--osm FILE`: a street map; its credit and what the map said (the
    /// layers go in `import`).
    pub(crate) map: Option<(String, Vec<String>)>,
    /// `--osm-title TEXT`: scored along the bottom of the map's frame.
    pub(crate) map_title: Option<String>,
    /// `--osm-names main|all`: the names scored along the map's roads.
    pub(crate) map_names: ll_engine::streetmap::Names,
    /// Saved offcuts of this material to cut spacers and fence arcs into
    /// (loaded by the caller; empty with `--no-offcuts`).
    pub(crate) offcuts: Vec<ll_model::offcut::Offcut>,
    /// `--no-offcuts`: neither use nor save offcuts.
    pub(crate) no_offcuts: bool,
    /// `--ring-frame`: the stacked-ring frame.
    pub(crate) frame: bool,
    /// The frame's back panel and keyhole hanger plates.
    pub(crate) frame_back: bool,
    /// `--printed-keyhole`: a printed keyhole insert for the back panel.
    pub(crate) printed_keyhole: bool,
    /// `--bambu-project`: every 3MF as a Bambu project, each part on its
    /// own filament slot.
    pub(crate) bambu_project: bool,
    /// `--bambu-profiles DIR`: where Bambu Studio's presets are (a folder
    /// holding `BBL.json`), when not where Bambu Studio keeps them.
    pub(crate) bambu_profiles: Option<String>,
    /// `--slice [BAMBU_STUDIO]`: each Bambu project sliced by the owner's
    /// Bambu Studio for its exact time and filament (`Some(None)`: found
    /// where it's usually installed).
    pub(crate) slice: Option<Option<String>>,
    /// `--print-filament NAME`: the filament for the printed structural
    /// parts (combs, frame, jig corners).
    pub(crate) print_filament: Option<String>,
    /// `--printed-jig`: printed jig corners in place of corner locators.
    pub(crate) printed_jig: bool,
    /// `--printed-frame`: a one-piece printed frame.
    pub(crate) printed_frame: bool,
    /// `--frame-joint`: the split printed frame's joint clearance, µm.
    pub(crate) frame_joint: Option<i32>,
    /// `--frame-wall`: the printed frame's wall thickness, µm.
    pub(crate) frame_wall: Option<i32>,
    /// `--frame-chamfer MM`: the printed frame's front edge chamfered.
    pub(crate) frame_chamfer: Option<i32>,
    /// `--insert-hole`: the printed frame's M3 insert pocket diameter, µm.
    pub(crate) insert_hole: Option<i32>,
    /// `--filament-price`: prices per kg, as given (checked when parsed).
    pub(crate) filament_prices: String,
    /// `--backlit`: no back layer, a diffuser behind.
    pub(crate) backlit: bool,
    /// `--combs`: printed edge combs instead of spacer discs.
    pub(crate) combs: bool,
    /// Crush ribs on the comb slots.
    pub(crate) crush_ribs: bool,
    /// `--printed-diffuser`: a backlit piece's diffuser printed in white.
    pub(crate) printed_diffuser: bool,
    /// `--backlight STRIP`: a light board of this strip behind a backlit
    /// piece's diffuser.
    pub(crate) backlight: Option<String>,
    /// `--wled-board ID`: the ESP board WLED runs on (default ESP32-S3).
    pub(crate) wled_board: Option<String>,
    /// `--backlight-distance MM`: the light board's distance behind the
    /// diffuser, µm.
    pub(crate) backlight_distance: Option<i32>,
    /// `--baffles`: pixel baffles between the light board's LEDs.
    pub(crate) baffles: bool,
    /// `--ring-grooves`: grooves in the printed frame's walls for the gap
    /// rings' strips.
    pub(crate) ring_grooves: bool,
    /// `--ring-standoff MM`: a forward ring's distance behind its band, µm.
    pub(crate) ring_standoff: Option<i32>,
    /// `--front-wash STRIP|WIDTH`: a ring of strip in a bay in front of
    /// the front layer, under the printed frame's lip.
    pub(crate) front_wash: Option<String>,
    /// `--front-ring STRIP|WIDTH`: a forward-facing ring in a channel in
    /// the printed frame's walls, behind a printed white band.
    pub(crate) front_ring: Option<String>,
    /// `--back-wash STRIP|WIDTH`: an edge-lit back, a ring of strip in a
    /// bay behind the back layer.
    pub(crate) back_wash: Option<String>,
    /// `--layer-thickness N=MM`: a layer's sheet measured thicker or
    /// thinner than `--thickness` (its comb slots fit it).
    pub(crate) layer_thickness: Vec<(usize, i32)>,
    /// `--layer-gap N=MM`: gap N (1: between layers 1 and 2, the back
    /// two) at its own depth.
    pub(crate) layer_gaps: Vec<(usize, i32)>,
    /// `--led-ring N=STRIP` (or `all=STRIP`): a ring of LEDs in gap N
    /// (0: every gap), its depth fitted to the strip unless given.
    pub(crate) led_rings: Vec<(usize, String)>,
    /// `--led-clearance MM`: room either side of a strip in its gap.
    pub(crate) led_clearance: Option<i32>,
    /// `--comb-fit MM`: clearance added to each comb slot, read off the
    /// print fit coupon (default `ll_print::comb::FIT`).
    pub(crate) comb_fit: i32,
    /// `--comb-fit` was given (it needs `--combs`).
    pub(crate) comb_fit_given: bool,
    /// `--diffuser-thickness MM`: the printed diffuser's thickness, picked
    /// off the thickness coupon.
    pub(crate) diffuser_thickness: Option<i32>,
    /// `--layer-material N=ID`: layers cut from another wood (layer number,
    /// 1 = back; 0 = the front), each on that wood's own sheets.
    pub(crate) layer_materials: Vec<(usize, String)>,
    /// `--through-dots`: a ring of holes through every layer's rim.
    pub(crate) through_dots: bool,
    /// The silhouette's tagged regions (from `--outline-svg`).
    pub(crate) regions: Vec<ll_model::project::Region>,
    /// `--region NAME=FAMILY@LAYER`: (region, family, layer number, 1 =
    /// back, 0 = the front).
    pub(crate) region_fills: Vec<(String, String, usize)>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            layers: 7,
            diameter: 260_000,
            spacers_high: 2,
            thickness: 3_000,
            stock: (304_800, 304_800),
            rules: Rules::default(),
            vortex: false,
            aligned: false,
            rosette: false,
            islamic: false,
            voronoi: false,
            sunflower: false,
            guilloche: false,
            apollonian: false,
            doyle: false,
            bokeh: false,
            kumiko: None,
            moire: None,
            fractal: None,
            opart: false,
            julia: None,
            chladni: false,
            ripple: None,
            shape: None,
            landscape: false,
            maze: false,
            multigrid: false,
            reaction: None,
            lsystem: None,
            knot: false,
            tracery: false,
            deco: false,
            hyperbolic: false,
            growth: false,
            isohedral: false,
            regionfill: false,
            kolam: false,
            topo: false,
            dem: None,
            photo: None,
            photo_path: None,
            depth: None,
            depth_map: None,
            subject: None,
            subject_clicks: Vec::new(),
            subject_auto: false,
            texture: None,
            relief: false,
            lbrn2: None,
            gcode: None,
            print_layers: Vec::new(),
            texture_tone: ll_gen::texture::Tone::Sun,
            faceted: false,
            seed: 1,
            sky: None,
            no_trees: false,
            trees: None,
            folk: None,
            glued: false,
            fence: false,
            tabs: false,
            finish: None,
            rect: None,
            silhouette: None,
            fill: None,
            import: None,
            import_opts: ll_engine::byo::Opts::default(),
            map: None,
            map_title: None,
            map_names: ll_engine::streetmap::Names::default(),
            offcuts: Vec::new(),
            no_offcuts: false,
            frame: false,
            frame_back: false,
            printed_keyhole: false,
            bambu_project: false,
            bambu_profiles: None,
            slice: None,
            print_filament: None,
            printed_jig: false,
            printed_frame: false,
            frame_joint: None,
            frame_wall: None,
            frame_chamfer: None,
            insert_hole: None,
            filament_prices: String::new(),
            combs: false,
            crush_ribs: false,
            printed_diffuser: false,
            backlight: None,
            wled_board: None,
            backlight_distance: None,
            baffles: false,
            ring_grooves: false,
            ring_standoff: None,
            front_wash: None,
            front_ring: None,
            back_wash: None,
            layer_thickness: Vec::new(),
            layer_gaps: Vec::new(),
            led_rings: Vec::new(),
            led_clearance: None,
            comb_fit: ll_print::comb::FIT,
            comb_fit_given: false,
            diffuser_thickness: None,
            backlit: false,
            layer_materials: Vec::new(),
            regions: Vec::new(),
            region_fills: Vec::new(),
            through_dots: false,
        }
    }
}

/// A sheet to write.
pub(crate) struct SheetFile {
    pub(crate) name: String,
    pub(crate) doc: Document,
    pub(crate) contents: String,
    /// Estimated cutting time, in words.
    pub(crate) time: String,
    /// `Some(i)`: cut into `Options::offcuts[i]`.
    pub(crate) offcut: Option<usize>,
    /// The free rectangles the sheet leaves.
    pub(crate) free: Vec<ll_model::offcut::Free>,
    /// The id of the wood it is.
    pub(crate) material: String,
    /// How that's cut.
    pub(crate) cut: ll_export::time::CutSettings,
}

/// What the run produced.
pub(crate) struct Outcome {
    pub(crate) sheets: Vec<SheetFile>,
    pub(crate) report: Vec<String>,
    pub(crate) assembly: Vec<String>,
    /// Estimated total cutting time, in words.
    pub(crate) total_time: String,
    /// The printable assembly sheet (HTML), written next to the SVGs.
    pub(crate) assembly_html: String,
    /// Files for the 3D printer: (name, bytes).
    pub(crate) prints: Vec<(String, Vec<u8>)>,
}

fn role_word(r: LayerRole) -> &'static str {
    match r {
        LayerRole::Back => "BACK",
        LayerRole::Body => "MID",
        LayerRole::Front => "FRONT",
    }
}

fn layer_label(i: usize, n: usize, role: LayerRole) -> String {
    format!("L{}of{n}-{}", i + 1, role_word(role))
}

/// The piece the options describe, every layer drawn for the wood it's cut
/// from.
pub(crate) fn piece(o: &Options) -> Piece {
    let Ok(own) = o.rules.profiles(o.thickness) else {
        return drawn(o, Wood::PLY);
    };
    let p = drawn(o, walls(&own));
    // (`run` says what's wrong with a wood or a layer that isn't there.)
    let Ok(stock) = stock(o, p.layers.len()) else {
        return p;
    };
    let in_step = [
        (o.moire.is_some(), Style::Moire),
        (o.kumiko.is_some(), Style::Kumiko),
        (o.tracery, Style::Tracery),
        (o.deco, Style::Deco),
    ]
    .iter()
    .any(|(on, style)| *on && style.in_step());
    stock.made(own, p, in_step, |wood| Some(drawn(o, wood)))
}

/// The piece, drawn for `wood`.
fn drawn(o: &Options, wood: Wood) -> Piece {
    let gap = i32::try_from(o.spacers_high).unwrap_or(2) * o.thickness;
    let um = |v: i32| ll_model::units::Um::new_checked(i64::from(v)).unwrap_or_default();
    // Its own outline, unless it's round.
    let outline = if let Some((pts, w, h, frame)) = &o.silhouette {
        Some(Outline::Silhouette {
            w: um(*w),
            h: um(*h),
            frame: um(*frame),
            points: std::sync::Arc::new(pts.clone()),
            regions: std::sync::Arc::new(o.regions.clone()),
        })
    } else {
        o.rect.map(|(w, h, r)| Outline::RoundedRect {
            w: um(w),
            h: um(h),
            r: um(r),
            frame: o.fill.map(um),
        })
    };
    let within = outline.clone().unwrap_or(Outline::Circle {
        diameter: um(o.diameter),
    });
    // The circle its pattern is drawn in, a rectangle's inscribed one; or the
    // one covering it all, where a frame cuts the pattern off.
    let (w, h) = within.size();
    let d = if within.frame().is_some() {
        let (w, h) = (i64::from(w), i64::from(h));
        i32::try_from((w * w + h * h).isqrt())
            .unwrap_or(o.diameter)
            .min(290_000)
    } else {
        w.min(h)
    };
    let photo = o
        .photo
        .as_deref()
        .and_then(ll_gen::topo::Heights::decode)
        .map(|p| {
            match o
                .depth_map
                .as_deref()
                .and_then(ll_gen::topo::Heights::decode)
            {
                Some(depth) => ll_gen::photo::with_depth(&p, &depth, ll_gen::photo::DEPTH_DETAIL),
                None => p,
            }
        })
        .map(
            |p| match o.subject.as_deref().and_then(ll_gen::topo::Heights::decode) {
                Some(mask) => ll_gen::photo::with_subject(&p, &mask),
                None => p,
            },
        );
    let mut p = if let Some(photo) = &photo {
        ll_gen::recipe::photo_piece(o.layers, within, gap, wood, photo)
    } else if o.topo {
        ll_gen::recipe::topo_piece_from(o.layers, d, gap, wood, o.dem.as_deref())
    } else if o.kolam {
        ll_gen::recipe::kolam_piece(o.layers, d, gap, wood)
    } else if o.regionfill {
        ll_gen::recipe::regionfill_piece(o.layers, d, gap, wood)
    } else if o.isohedral {
        ll_gen::recipe::isohedral_piece(o.layers, d, gap, wood)
    } else if o.growth {
        ll_gen::recipe::growth_piece(o.layers, d, gap, wood)
    } else if o.hyperbolic {
        ll_gen::recipe::hyperbolic_piece(o.layers, d, gap, wood)
    } else if o.deco {
        ll_gen::recipe::deco_piece(o.layers, d, gap, wood)
    } else if o.tracery {
        ll_gen::recipe::tracery_piece(o.layers, d, gap, wood)
    } else if o.knot {
        ll_gen::recipe::knot_piece(o.layers, d, gap, wood)
    } else if let Some(l) = o.lsystem {
        ll_gen::recipe::lsystem_piece(o.layers, d, gap, wood, l)
    } else if let Some(r) = o.reaction {
        ll_gen::recipe::reaction_piece(o.layers, d, gap, wood, r)
    } else if o.multigrid {
        ll_gen::recipe::multigrid_piece(o.layers, d, gap, wood)
    } else if o.maze {
        ll_gen::recipe::maze_piece(o.layers, d, gap, wood)
    } else if o.landscape {
        ll_gen::recipe::landscape(
            lit_sky(o).unwrap_or(o.layers),
            within,
            gap,
            wood,
            ll_gen::recipe::Scene {
                faceted: o.faceted,
                sky: sky(o),
                lit: lit_sky(o).is_some(),
                trees: if o.no_trees {
                    None
                } else {
                    o.trees.or(ll_gen::landscape::Growth::named("firs"))
                },
                seed: o.seed,
            },
        )
    } else if o.sunflower {
        ll_gen::recipe::sunflower_piece(o.layers, d, gap, wood)
    } else if o.guilloche {
        ll_gen::recipe::guilloche_piece(o.layers, d, gap, wood)
    } else if o.apollonian {
        ll_gen::recipe::apollonian_piece(o.layers, d, gap, wood)
    } else if o.doyle {
        ll_gen::recipe::doyle_piece(o.layers, d, gap, wood)
    } else if o.bokeh {
        ll_gen::recipe::bokeh_piece(o.layers, d, gap, wood)
    } else if let Some(k) = o.kumiko {
        ll_gen::recipe::kumiko_piece(o.layers, d, gap, wood, k)
    } else if let Some(f) = o.moire {
        ll_gen::recipe::moire_piece(o.layers, d, gap, wood, f)
    } else if let Some(k) = o.fractal {
        ll_gen::recipe::fractal_piece(o.layers, d, gap, wood, k)
    } else if o.opart {
        ll_gen::recipe::opart_piece(d, gap, wood)
    } else if let Some(expr) = &o.shape {
        // `parse` checked the preset's name.
        o.folk
            .as_deref()
            .and_then(|f| ll_gen::recipe::folk_piece(o.layers, d, gap, wood, f))
            .unwrap_or_else(|| ll_gen::recipe::shape_piece(o.layers, d, gap, wood, expr.as_deref()))
    } else if o.chladni {
        ll_gen::recipe::chladni_piece(o.layers, d, gap, wood)
    } else if let Some(k) = o.ripple {
        ll_gen::recipe::ripple_piece(o.layers, d, gap, wood, k)
    } else if let Some(c) = o.julia.as_deref() {
        // `parse` checked c, and every allowed diameter keeps the deepest
        // window clear of the set.
        ll_gen::recipe::julia_piece(o.layers, d, gap, wood, c)
            .unwrap_or_else(|| mandala_piece(o.layers, d, gap, wood))
    } else if o.voronoi {
        ll_gen::recipe::voronoi_piece(o.layers, d, gap, wood)
    } else if o.islamic {
        ll_gen::recipe::islamic_piece(o.layers, d, gap, wood)
    } else if o.rosette {
        ll_gen::recipe::rosette_piece(o.layers, d, gap, wood)
    } else if o.aligned {
        ll_gen::recipe::aligned_piece(o.layers, d, gap, wood)
    } else if o.vortex {
        ll_gen::recipe::vortex_piece(o.layers, d, gap, wood)
    } else {
        mandala_piece(o.layers, d, gap, wood)
    };
    if o.glued {
        p.assembly = ll_model::project::Assembly::Glued;
    }
    if let Some(outline) = outline {
        p.outline = outline;
        ll_gen::recipe::without_hang_holes(&mut p);
    }
    // Bring-your-own layers: the drawing's outline and layers, as drawn.
    if let Some((layers, _)) = &o.import
        && let Ok(b) = ll_engine::byo::piece(layers, p.assembly, o.import_opts)
    {
        p.outline = b.piece.outline;
        p.layers = b.piece.layers;
        p.form = b.piece.form;
        p.next_id = b.piece.next_id;
        o.map_names.onto(&mut p);
        // A street map's title, scored along the bottom of the front frame.
        if let Some(t) = &o.map_title
            && let Some(front) = p.layers.last_mut()
        {
            let l = std::sync::Arc::make_mut(front);
            if let Some(band) = l.bands.first_mut() {
                *band = ll_model::imported::with_title(band, t, o.rect.is_none());
            }
        }
    }
    // An engrave texture on the back layer, where the layers in front
    // let it show.
    if let Some(kind) = o.texture {
        p = ll_gen::recipe::with_texture(p, kind, o.texture_tone);
    }
    p.make.fence = o.fence;
    p.make.frame = o.frame;
    p.make.frame_back = (o.frame || o.printed_frame) && o.frame_back;
    p.make.insert_hole_um = o
        .insert_hole
        .filter(|_| p.make.frame_back && o.printed_frame);
    p.make.printed_keyhole = p.make.frame_back && o.printed_keyhole;
    p.make.backlight_strip = o.backlight.clone().filter(|_| o.backlit);
    p.make.led_controller = o.wled_board.clone();
    p.make.backlight_distance_um = o.backlight_distance.filter(|_| o.backlight.is_some());
    p.make.baffles = o.baffles && o.backlight.is_some();
    p.make.ring_grooves = o.ring_grooves && o.printed_frame;
    p.make.ring_standoff_um = o.ring_standoff.filter(|_| o.front_ring.is_some());
    p.make.front_wash = o.front_wash.as_deref().map(wash_ring);
    p.make.front_ring = o.front_ring.as_deref().map(wash_ring);
    p.make.back_wash = o.back_wash.as_deref().map(wash_ring);

    p.make.printed_jig = o.fence && o.printed_jig;
    p.make.printed_frame = o.printed_frame;
    p.make.frame_joint_um = o.frame_joint.filter(|_| o.printed_frame);
    p.make.frame_wall_um = o.frame_wall.filter(|_| o.printed_frame);
    p.make.frame_chamfer_um = o.frame_chamfer.filter(|_| o.printed_frame);
    if o.comb_fit_given {
        p.make.comb_fit_um = Some(o.comb_fit);
    }
    p.make.diffuser_um = o.diffuser_thickness;
    p.make.combs = o.combs && !o.glued;
    p.make.comb_ribs = p.make.combs && o.crush_ribs;
    p.make.printed_diffuser = o.printed_diffuser && o.backlit;
    if lit_sky(o).is_some() {
        p.make.backlit = true;
    } else if o.backlit {
        ll_gen::recipe::backlit(&mut p);
    }
    if o.through_dots {
        ll_gen::recipe::with_through_dots(&mut p);
    }
    if !o.region_fills.is_empty() {
        let n = p.layers.len();
        let fills: Vec<(String, String, usize)> = o
            .region_fills
            .iter()
            .map(|(r, f, k)| {
                let at = if *k == 0 { n.saturating_sub(1) } else { k - 1 };
                (r.clone(), f.clone(), at)
            })
            .collect();
        ll_gen::recipe::with_regions(&mut p, &fills);
    }
    p.make.tabs = o.tabs;
    p
}

/// What's in a landscape's sky.
fn sky(o: &Options) -> ll_gen::recipe::Sky {
    o.sky
        .unwrap_or_else(|| ll_gen::recipe::Scene::default().sky)
}

/// The layers of wood of a landscape whose sky the light comes through.
fn lit_sky(o: &Options) -> Option<u32> {
    let lit = o.landscape && o.backlit;
    lit.then(|| sky(o).lit(o.layers)).flatten()
}

/// "spaced 6 mm" or "glued".
fn assembly_words(o: &Options) -> String {
    if o.glued {
        "glued".to_owned()
    } else {
        format!(
            "spaced {} mm",
            mm(i32::try_from(o.spacers_high).unwrap_or(2) * o.thickness)
        )
    }
}

/// What a piece of `n` layers is cut from: its own wood, and the ones that
/// `--layer-material` names.
pub(crate) fn stock(o: &Options, n: usize) -> Result<Stock, String> {
    let own = o.rules.material()?;
    let all = &crate::catalog::get()?.profiles;
    let mut layers = vec![None; n];
    for (k, id) in &o.layer_materials {
        let i = if *k == 0 { n.saturating_sub(1) } else { k - 1 };
        let layer = layers.get_mut(i).ok_or_else(|| {
            format!("--layer-material: there is no layer {k} (the piece has {n})")
        })?;
        *layer = Some(here(all, id, &own.machine).ok_or_else(|| {
            format!(
                "--layer-material: no material `{id}` for this laser (`ll-cli profiles` lists them)"
            )
        })?);
    }
    Ok(Stock::new(&own, layers).stained(o.finish.as_deref()))
}

/// Evaluates, reports, gates and nests the mandala.
pub(crate) fn run(o: &Options) -> Result<Outcome, String> {
    let machine_notes = crate::piece::machine_check(&o.rules, o.stock)?;
    let mut p = piece(o);
    let gap_notes = apply_gaps(&mut p, o)?;
    if let Some(name) = &o.print_filament {
        let f = crate::filaments::pick(name, o.bambu_profiles.as_deref())?;
        p.make.print_filament = Some(ll_engine::filament::record(&f));
    }
    p.make.relief = o.relief;
    // A mixed stack: the layers printed instead of cut.
    for (k, name) in &o.print_layers {
        let n = p.layers.len();
        let layer = if *k == 0 { n } else { *k };
        if layer > n {
            return Err(format!(
                "--print-layer: there is no layer {layer} (the piece has {n})"
            ));
        }
        let f = match name {
            Some(name) => crate::filaments::pick(name, o.bambu_profiles.as_deref())?,
            None => ll_print::printer::PLA_BASIC_JADE_WHITE,
        };
        p.make
            .printed_layers
            .retain(|l| l.layer as usize != layer - 1);
        p.make.printed_layers.push(ll_model::project::PrintedLayer {
            layer: u32::try_from(layer - 1).unwrap_or(0),
            filament: ll_engine::filament::record(&f),
        });
    }
    let n = p.layers.len();
    let stock = stock(o, n)?;
    let profiles = stock.profiles(o.rules.profiles(o.thickness)?, &p);
    let eval = Evaluator::new(1 << 30)
        .evaluate(&p, &profiles, Lod::Full)
        .map_err(|e| e.to_string())?;
    let mut report = machine_notes;
    for (layers, m) in stock.others().iter().zip(&stock.woods()[1..]) {
        report.push(format!("info: {layers} {}", crate::piece::about(m)));
    }
    report.extend(gap_notes);
    if let Some((layers, notes)) = &o.import {
        let names: Vec<&str> = layers.iter().map(|(n, _)| n.as_str()).collect();
        let (w, h) = p.outline.size();
        let what = if o.map.is_some() { "map" } else { "import" };
        let how = match o.import_opts.bridge {
            ll_engine::byo::Bridge::None if o.map.is_none() => {
                ", cut as drawn (nothing bridged or thickened: the checks below say what's thin or loose)"
            }
            _ => "",
        };
        report.push(format!(
            "info: {what}: {}, back to front: {}; {} × {} mm{how}.",
            count(layers.len(), "layer"),
            names.join(", "),
            ll_export::svg::write::mm(w),
            ll_export::svg::write::mm(h)
        ));
        if let Ok(b) = ll_engine::byo::piece(layers, p.assembly, o.import_opts) {
            report.extend(b.notes.iter().map(|n| format!("info: import: {n}")));
        }
        report.extend(notes.iter().map(|n| format!("warning: import: {n}.")));
    }
    if let Some(p) = o.folk.as_deref().and_then(ll_gen::folk::preset) {
        report.push(format!("Folk paper-cut `{}`: {}.", p.name, p.credit));
    }
    if let Some((credit, notes)) = &o.map {
        report.push(format!(
            "info: map: {credit}: the credit is on the assembly sheet."
        ));
        report.extend(notes.iter().map(|n| format!("info: map: {n}.")));
    }
    for (i, layer) in eval.layers.iter().enumerate() {
        let own = p.layers.get(i).and_then(|l| l.name.as_deref());
        let own = own.map_or_else(String::new, |name| format!(" ({name})"));
        let name = format!("layer {} of {n}{own}", i + 1);
        for failure in &layer.geom.layer().failures {
            report.push(format!("error: {name}: {failure}"));
        }
        let found: Vec<_> = eval
            .issues
            .iter()
            .filter(|x| x.index == i && x.finding.code != IssueCode::FeatureFailed)
            .map(|x| x.finding.clone())
            .collect();
        report.extend(crate::piece::describe_all(
            &found,
            &name,
            " (from the layer's centre)",
        ));
        let solid = layer.geom.layer().filled.len();
        if solid > 0 {
            report.push(format!(
                "info: {name}: {} too small to cut, left solid, e.g. {}",
                count(solid, "cell"),
                describe_filled(layer.geom.layer().filled[0]).trim_start_matches("info: ")
            ));
        }
    }
    if p.make.backlit
        && let Some(t) = ll_engine::backlit::through_light(&p, &eval)
    {
        let pct = t.share() * 100.0;
        report.push(if t.dark() {
            format!(
                "warning: backlit, but only {pct:.1}% of the window lets light straight through every layer: it will look dark. Use larger openings toward the back, or fewer layers."
            )
        } else {
            format!("info: backlit: {pct:.0}% of the window lets light straight through every layer.")
        });
    }
    let mut prints = Vec::new();
    // Our print-time estimate for each 3MF, seconds, to set beside
    // Bambu Studio's when `--slice` slices them.
    let mut ours: BTreeMap<String, f64> = BTreeMap::new();
    if p.make.combs {
        let mut t = vec![o.thickness; n];
        for &(k, v) in &o.layer_thickness {
            let at = if k == 0 { n.saturating_sub(1) } else { k - 1 };
            if let Some(slot) = t.get_mut(at) {
                *slot = v;
            } else {
                return Err(format!("--layer-thickness: there is no layer {k} (1–{n})"));
            }
        }
        let c = ll_engine::combs::combs(&p, Some(&eval), &t, o.comb_fit)?;
        report.extend(c.notes.iter().map(|w| format!("warning: combs: {w}")));
        if ll_engine::frame_print::frame_printed(&p) {
            // The frame's walls are sized for combs at the stock thickness.
            let walls = ll_engine::frame_print::frame_depth(&p, o.thickness);
            if c.comb.length > walls {
                report.push(format!(
                    "warning: combs: with these sheet thicknesses the combs are {} mm long, longer than the printed frame's {} mm walls, so the back panel won't sit flat: set --thickness to the thickest sheet.",
                    ll_export::svg::write::mm(c.comb.length),
                    ll_export::svg::write::mm(walls)
                ));
            } else {
                report.push(if ll_engine::frame_print::front_wash(&p).is_some() {
                    format!(
                        "info: combs: standing in notches in the printed frame's walls on its lip, their front fingers {} mm long to hold the front layer off it for the front wash; {} mm of play behind them.",
                        ll_export::svg::write::mm(ll_engine::frame_print::wash_bay(&p)),
                        ll_export::svg::write::mm(walls - c.comb.length)
                    )
                } else {
                    format!(
                        "info: combs: open at the front, standing in notches in the printed frame's walls on its lip, which holds the front layer; {} mm of play behind them.",
                        ll_export::svg::write::mm(walls - c.comb.length)
                    )
                });
            }
        }
        report.push(format!(
            "info: combs: {} edge combs, {} × {} mm, {} mm thick; slots {} (each layer's sheet + {} mm{}); {}.",
            c.sites.len(),
            ll_export::svg::write::mm(c.comb.length),
            ll_export::svg::write::mm(c.comb.height),
            ll_export::svg::write::mm(ll_print::comb::THICKNESS),
            c.comb
                .slots
                .iter()
                .map(|(a, b)| ll_export::svg::write::mm(b - a))
                .collect::<Vec<_>>()
                .join(", "),
            ll_export::svg::write::mm(o.comb_fit),
            if p.make.comb_ribs {
                ", + 0.3 mm for a 0.3 mm crush rib on each wall"
            } else {
                ""
            },
            ll_engine::combs::filament_words(&c)
        ));
        ours.insert("combs.3mf".to_owned(), ll_engine::combs::print_seconds(&c));
        prints.push(("combs.3mf".to_owned(), ll_engine::combs::three_mf(&c)?));
        prints.push(("comb.stl".to_owned(), ll_engine::combs::stl(&c)));
    }
    if ll_engine::hanger::keyhole_printed(&p)
        && ll_engine::export::back_panel(&p, o.stock, o.thickness)
    {
        let (solid, bytes, words) = ll_engine::hanger::keyhole_insert()?;
        report.push(format!(
            "info: keyhole insert: printed in place of the hanger plates; {words}."
        ));
        ours.insert(
            "keyhole.3mf".to_owned(),
            ll_engine::hanger::keyhole_seconds(&solid),
        );
        prints.push(("keyhole.3mf".to_owned(), bytes));
        prints.push(("keyhole.stl".to_owned(), ll_print::stl::stl(&solid)));
    }
    if p.make.printed_frame {
        if ll_engine::frame_print::frame_printed(&p) {
            let made = ll_engine::frame_print::printed_frame(&p, o.stock, o.thickness)?;
            let n = made.solids.len();
            report.push(format!(
                "info: frame: printed in {}, {} mm deep, its lip over the front layer's rim by 3 mm; {}.",
                if n == 1 {
                    "one piece".to_owned()
                } else {
                    format!("{n} pieces joined by half-laps and filament pins")
                },
                ll_export::svg::write::mm(ll_engine::frame_print::frame_depth(&p, o.thickness)),
                made.words
            ));
            if let Some(w) = ll_engine::frame_print::print_check(&p, o.stock, o.thickness)? {
                report.push(format!("warning: frame: {w}"));
            }
            if let Some(k) = ll_engine::frame_print::pockets(&p, o.stock, o.thickness)? {
                report.push(format!(
                    "info: frame: back panel screwed on with {} M3 screws into heat-set inserts, in {} mm pockets {} mm deep in the walls' back edge.",
                    k.at.len(),
                    ll_export::svg::write::mm(k.hole),
                    ll_export::svg::write::mm(ll_print::frame::INSERT_DEPTH)
                ));
            } else if p.make.frame_back {
                let why = if ll_engine::export::back_fits(&p, o.stock) {
                    format!(
                        "its screws' inserts need the stack at least {} mm deep, and this one is {} mm",
                        ll_export::svg::write::mm(ll_print::frame::INSERT_MIN_DEPTH),
                        ll_export::svg::write::mm(ll_engine::frame_print::frame_depth(
                            &p,
                            o.thickness
                        ))
                    )
                } else {
                    "the panel, as big as the frame's outer edge, doesn't fit the sheet".to_owned()
                };
                report.push(format!(
                    "warning: frame: no back panel: {why}. It hangs from the back layer's hang hole instead."
                ));
            }
            ours.extend(
                made.plates
                    .iter()
                    .cloned()
                    .zip(made.seconds.iter().copied()),
            );
            prints.extend(made.files);
        } else if p.make.combs
            && (ll_engine::frame_print::fits(&p)
                || !matches!(p.outline, ll_model::project::Outline::Silhouette { .. }))
        {
            report.push(
                "warning: frame: no printed frame: the split frame's joints would cut through a comb's notch (or there's no place for the combs); the combs hold the stack without it.".to_owned(),
            );
        } else {
            report.push(format!(
                "warning: frame: a printed frame for this piece doesn't fit the {}'s bed whole (up to {} mm across), and only round and rectangular frames are split into pieces; use --ring-frame for the laser frame.",
                ll_print::printer::X2D.name,
                ll_export::svg::write::mm(
                    ll_print::printer::X2D.bed.0 - 10_000 - 2 * (ll_print::frame::FIT + ll_engine::frame_print::wall(&p))
                )
            ));
        }
    }
    if p.make.printed_jig {
        if ll_engine::jig::jig_asked(&p, o.stock, o.thickness) {
            match ll_engine::jig::jig_corners(&p, o.stock, o.thickness)? {
                Some(j) => {
                    report.push(format!(
                        "info: jig corners: 2 printed, {} mm tall, in place of the corner locators; {}.",
                        ll_export::svg::write::mm(j.height),
                        ll_engine::jig::filament_words(&j)
                    ));
                    if let Some(w) = &j.check {
                        report.push(format!("warning: jig corners: {w}"));
                    }
                    ours.insert("jig.3mf".to_owned(), ll_engine::jig::print_seconds(&j));
                    prints.push(("jig.3mf".to_owned(), ll_engine::jig::three_mf(&j)?));
                    prints.push(("jig.stl".to_owned(), ll_engine::jig::stl(&j)));
                }
                None => report.push(format!(
                    "warning: jig corners: the pair doesn't fit the {}'s bed, so the corner locators are cut instead.",
                    ll_print::printer::X2D.name
                )),
            }
        } else {
            report.push(
                "info: jig corners: not needed; the piece gets a whole fence ring (or arcs, if round) on the sheet."
                    .to_owned(),
            );
        }
    }
    for pl in &p.make.printed_layers {
        let i = pl.layer as usize;
        match ll_engine::relief::layer_plate(&p, &eval, i, o.thickness) {
            Ok((solid, bytes, words)) => {
                ours.insert(
                    format!("L{}_plate.3mf", i + 1),
                    ll_engine::relief::print_seconds(core::slice::from_ref(&solid)),
                );
                report.push(format!(
                    "info: printed layer {}: L{}_plate.3mf, printed instead of cut (no sheet for it): {words}.",
                    i + 1,
                    i + 1
                ));
                prints.push((format!("L{}_plate.3mf", i + 1), bytes));
            }
            Err(e) => return Err(format!("--print-layer: {e}")),
        }
    }
    if p.make.relief {
        match ll_engine::relief::relief(&p, &eval, o.thickness) {
            Ok((bands, bytes, words)) => {
                ours.insert(
                    "relief.3mf".to_owned(),
                    ll_engine::relief::print_seconds(&bands),
                );
                report.push(format!(
                    "info: colour relief: relief.3mf, the layers as one print, face up: {words}. Give each band its filament in the slicer (back dark, front light by default)."
                ));
                prints.push(("relief.3mf".to_owned(), bytes));
            }
            Err(e) => report.push(format!("warning: colour relief: {e}.")),
        }
    }
    if p.make.printed_diffuser {
        if ll_engine::backlit::diffuser_printed(&p) {
            let (solid, bytes, words) = ll_engine::backlit::printed_diffuser(&p)?;
            report.push(format!(
                "info: diffuser: printed, {} mm thick; {words}.",
                ll_export::svg::write::mm(solid.bounds().1[2])
            ));
            if let Some(w) = ll_engine::backlit::diffuser_check(&p)? {
                report.push(format!("warning: diffuser: {w}"));
            }
            ours.insert(
                "diffuser.3mf".to_owned(),
                ll_engine::backlit::diffuser_seconds(&solid),
            );
            prints.push(("diffuser.3mf".to_owned(), bytes));
            prints.push(("diffuser.stl".to_owned(), ll_print::stl::stl(&solid)));
        } else {
            report.push(format!(
                "warning: diffuser: {} mm is too big for the {}'s bed, so buy it in opal acrylic (the BOM says what size).",
                ll_export::svg::write::mm(p.outline.size().0.max(p.outline.size().1)),
                ll_print::printer::X2D.name
            ));
        }
    }
    if o.bambu_project {
        bambu_projects(
            &mut prints,
            &mut report,
            o.bambu_profiles.as_deref(),
            &ll_engine::filament::structural(&p),
        )?;
        if let Some(exe) = &o.slice {
            slice_projects(&prints, &ours, &mut report, exe.as_deref())?;
        }
    }
    if let Some(st) = ll_engine::frame_print::back_wash(&p) {
        report.push(format!(
            "info: edge-lit back: a {} mm strip in a {} mm bay behind the back layer, lighting {}.",
            ll_export::svg::write::mm(st.width),
            ll_export::svg::write::mm(ll_engine::frame_print::back_bay(&p)),
            if ll_engine::frame_print::screwed_back(&p, o.stock, o.thickness) {
                "the back panel's whitened face"
            } else {
                "the wall behind (no back panel: add --frame-back to light a white panel instead)"
            }
        ));
    } else if o.back_wash.is_some() {
        report.push("warning: edge-lit back: this piece gets no printed frame, so there are no walls for the ring.".to_owned());
    }
    if let Some(st) = ll_engine::frame_print::front_wash(&p) {
        report.push(format!(
            "info: front wash: a {} mm strip in a {} mm bay in front of the front layer, under a {} mm lip{}.",
            ll_export::svg::write::mm(st.width),
            ll_export::svg::write::mm(ll_engine::frame_print::wash_bay(&p)),
            ll_export::svg::write::mm(ll_engine::frame_print::lip_overlap(&p)),
            if p.make.combs {
                ", the combs' front fingers holding the front layer off the lip"
            } else {
                ", the front layer on 6 pads"
            }
        ));
    } else if o.front_wash.is_some() {
        report.push("warning: front wash: this piece gets no printed frame, so there's no lip to wash under.".to_owned());
    }
    if let Some(st) = ll_engine::front_ring::strip(&p) {
        let (solid, bytes, words) = ll_engine::front_ring::printed_band(&p)?;
        report.push(format!(
            "info: forward ring: a {} mm strip lying flat in a {} mm channel in the frame's {} mm walls, its LEDs {} mm behind a white band ({} mm thick) round the front layer; the band prints as ring_band.3mf, {words}.",
            ll_export::svg::write::mm(st.width),
            ll_export::svg::write::mm(ll_engine::front_ring::channel_width(&p, &st)),
            ll_export::svg::write::mm(ll_engine::frame_print::wall(&p)),
            ll_export::svg::write::mm(ll_engine::front_ring::standoff(&p)),
            ll_export::svg::write::mm(ll_engine::front_ring::band(&p)),
        ));
        prints.push(("ring_band.3mf".to_owned(), bytes));
        prints.push(("ring_band.stl".to_owned(), ll_print::stl::stl(&solid)));
    } else if o.front_ring.is_some() {
        report.push(format!(
            "warning: forward ring: it needs a printed frame in one piece (up to {} mm across with its wider walls), so this piece gets none.",
            ll_export::svg::write::mm(
                ll_print::printer::X2D.bed.0 - 10_000 - 2 * (ll_print::frame::FIT + ll_engine::frame_print::wall(&p))
            )
        ));
    }
    if let Some(m) = ll_engine::backlight::of(&p) {
        let doc = ll_engine::backlight::board(&p, &m, profiles.own.kerf())?;
        report.push(format!(
            "info: light board: {} runs of {} ({} LEDs, {:.2} m), rows {} mm apart, {} mm behind the diffuser{}; light_board.svg.",
            m.runs.len(),
            m.strip.id,
            m.leds(),
            f64::from(m.length()) / 1_000_000.0,
            ll_export::svg::write::mm(m.pitch),
            ll_export::svg::write::mm(m.distance),
            if m.strip.watts_per_metre > 0 {
                format!(", up to {:.0} W", m.watts())
            } else {
                String::new()
            }
        ));
        prints.push((
            "light_board.svg".to_owned(),
            ll_export::svg::write::write(&doc).into_bytes(),
        ));
        if p.make.baffles {
            let (slats, height) = ll_engine::baffles::baffles(&p, &m, o.thickness);
            let docs = ll_engine::baffles::sheets(
                &slats,
                height,
                o.thickness,
                (m.strip.width, m.strip.height),
                o.stock,
                profiles.own.kerf(),
            )?;
            report.push(format!(
                "info: pixel baffles: {} slats {} mm tall in a grid over the light board's LEDs, on {}: baffles_1.svg…; paint them black.",
                slats.len(),
                ll_export::svg::write::mm(height),
                count(docs.len(), "sheet")
            ));
            for (k, d) in docs.iter().enumerate() {
                prints.push((
                    format!("baffles_{}.svg", k + 1),
                    ll_export::svg::write::write(d).into_bytes(),
                ));
            }
        }
    } else if o.backlight.is_some() {
        report.push("warning: light board: no strip run fits inside this outline.".to_owned());
    }
    // WLED setup for every LED ring and the light board.
    let mut leds = ll_engine::wled::setup(&p, o.thickness);
    // A light board's pixels under solid wood stay dark (PLAN §5.4).
    if leds.board.is_some()
        && let Some(t) = ll_engine::backlit::through_light(&p, &eval)
    {
        let dark = ll_engine::wled::mask_dark(&mut leds, &t.region);
        if dark > 0 {
            report.push(format!(
                "info: WLED: {dark} of the light board's LEDs light only solid wood; 2d-gaps.json keeps them dark (counted, never lit), and the supply is sized without them."
            ));
        }
    }
    let (wled, wled_notes) = ll_engine::wled::files(&leds);
    if !wled.is_empty() {
        let pixels: u32 = leds.rings.iter().map(ll_engine::wled::Ring::pixels).sum();
        report.push(format!(
            "info: WLED: {}{}; wled/README.txt says what to set.",
            if leds.rings.is_empty() {
                String::new()
            } else {
                format!(
                    "{}, {pixels} pixels on one data line",
                    count(leds.rings.len(), "ring")
                )
            },
            leds.board.as_ref().map_or(String::new(), |b| format!(
                "{}light board as a {} × {} 2D matrix",
                if leds.rings.is_empty() { "" } else { "; " },
                b.width,
                b.height
            ))
        ));
    }
    for n in wled_notes {
        report.push(format!("warning: WLED: {n}."));
    }
    prints.extend(wled);
    let acks: BTreeSet<IssueId> = if o.rules.accept_notes {
        eval.issues
            .iter()
            .filter(|i| i.finding.code.severity() == Severity::Advisory)
            .map(|i| i.id)
            .collect()
    } else {
        BTreeSet::new()
    };
    let woods = stock.for_export();
    let sheets =
        match ll_engine::export::export_sheets_woods(&p, &eval, &acks, o.stock, &o.offcuts, &woods)
            .map_err(|e| e.to_string())?
        {
            Ok(s) => s,
            Err(NestBlocked::Gate(why)) => {
                report.extend(why.iter().map(ToString::to_string));
                return Ok(Outcome {
                    sheets: Vec::new(),
                    report,
                    assembly: Vec::new(),
                    total_time: String::new(),
                    assembly_html: String::new(),
                    prints: Vec::new(),
                });
            }
            Err(NestBlocked::TooBig(why)) => {
                report.push(format!("Not written: {why}."));
                return Ok(Outcome {
                    sheets: Vec::new(),
                    report,
                    assembly: Vec::new(),
                    total_time: String::new(),
                    assembly_html: String::new(),
                    prints: Vec::new(),
                });
            }
        };
    let prices = ll_print::estimate::parse_prices(&o.filament_prices)?;
    let names = stock.names();
    let bom = ll_engine::export::bom_priced(&p, &sheets, o.stock, o.thickness, &names, &prices);
    let roles: Vec<LayerRole> = p.layers.iter().map(|l| l.role).collect();
    let files: Vec<SheetFile> = sheets
        .into_iter()
        .enumerate()
        .map(|(k, s)| {
            let layers: Vec<String> = s
                .parts
                .iter()
                .filter_map(|part| match part {
                    PartKind::Layer(i) => Some(layer_label(*i, n, roles[*i])),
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
            let fences = s
                .parts
                .iter()
                .filter(|x| matches!(x, PartKind::Fence(_)))
                .count();
            let spacers = s.parts.iter().filter(|x| **x == PartKind::Spacer).count();
            let arcs = s
                .parts
                .iter()
                .filter(|x| **x == PartKind::FenceSegment)
                .count();
            let what = if !layers.is_empty() {
                layers.join("+")
            } else if s.offcut.is_some() {
                "in-offcut".to_owned()
            } else if s.parts.contains(&PartKind::FrameBack) {
                "frame-back".to_owned()
            } else if s.parts.contains(&PartKind::FrameLip) {
                "frame-lip".to_owned()
            } else if s.parts.contains(&PartKind::FrameRing) {
                "frame-ring".to_owned()
            } else if arcs > 0 || s.parts.iter().any(|x| matches!(x, PartKind::Locator(_))) {
                "fence".to_owned()
            } else {
                "spacers".to_owned()
            };
            let mut contents = layers.join(", ");
            if fences > 0 {
                contents.push_str(if o.frame {
                    ", with its frame ring"
                } else {
                    ", with its fence ring"
                });
            }
            let locs = s
                .parts
                .iter()
                .filter(|x| matches!(x, PartKind::Locator(_)))
                .count();
            if locs > 0 {
                if !contents.is_empty() {
                    contents.push_str(", ");
                }
                contents.push_str(&format!("{locs} corner locators"));
            }
            let frame_parts = s
                .parts
                .iter()
                .filter(|x| {
                    matches!(
                        x,
                        PartKind::FrameRing | PartKind::FrameLip | PartKind::FrameBack | PartKind::Hanger(_)
                    )
                })
                .count();
            if frame_parts > 0 {
                if !contents.is_empty() {
                    contents.push_str(", ");
                }
                contents.push_str(if s.parts.contains(&PartKind::FrameBack) {
                    "the frame's back panel and hanger plates"
                } else if s.parts.contains(&PartKind::Hanger(0)) {
                    "the hanger plates"
                } else if s.parts.contains(&PartKind::FrameLip) {
                    "the frame's front lip"
                } else {
                    "a frame ring"
                });
            }
            if arcs > 0 {
                if !contents.is_empty() {
                    contents.push_str(", ");
                }
                contents.push_str(&format!("{arcs} fence arcs"));
            }
            if spacers > 0 {
                if !contents.is_empty() {
                    contents.push_str(", ");
                }
                contents.push_str(&format!("{spacers} spacers"));
            }
            let other = stock.other(s.wood);
            if let Some(m) = other {
                contents.push_str(&format!(" (in {})", m.name));
            }
            if let Some(off) = s.offcut.and_then(|i| o.offcuts.get(i)) {
                contents.push_str(&format!(
                    ", cut into the leftover of {} (put it back on the bed in the corner it was cut in)",
                    off.from
                ));
            }
            let wood = other.unwrap_or_else(|| stock.own());
            SheetFile {
                name: match other {
                    None => format!("{:02}_mandala_{what}.svg", k + 1),
                    Some(m) => format!("{:02}_mandala_{what}_{}.svg", k + 1, m.id),
                },
                doc: crate::piece::adapt(&o.rules, &s.doc),
                contents,
                time: String::new(),
                offcut: s.offcut,
                free: s.free,
                material: wood.id.clone(),
                cut: ll_export::time::CutSettings::of(wood),
            }
        })
        .collect();
    let mut assembly = ll_export::adapter::notes(o.rules.software);
    assembly.push("Materials and parts:".to_owned());
    assembly.extend(
        ll_export::bom::text(&bom)
            .into_iter()
            .map(|l| format!("  {l}")),
    );
    assembly.extend(ll_engine::export::assembly_steps(
        &p,
        files.len(),
        o.stock,
        o.thickness,
    ));
    let motion = crate::catalog::get()?
        .profiles
        .machine(&stock.own().machine)
        .map_or_else(
            || ll_export::time::Motion::for_controller(ll_model::profiles::Controller::Grbl),
            ll_export::time::Motion::for_machine,
        );
    let estimates: Vec<_> = files
        .iter()
        .map(|f| ll_export::time::estimate(&f.doc, f.cut, &motion))
        .collect();
    let mut files = files;
    for (f, e) in files.iter_mut().zip(&estimates) {
        f.time = e.words();
    }
    let mut total_time = ll_export::time::sum(&estimates).words();
    if (motion.factor - 1.0).abs() > 1e-9 {
        total_time.push_str(&format!(
            " (corrected × {:.2} from your timed sheet)",
            motion.factor
        ));
    } else {
        total_time.push_str(" (an estimate until a sheet is timed: `ll-cli time-calibrate`)");
    }
    let cutter = o.rules.cutter()?;
    let html = ll_export::assembly::html(&ll_export::assembly::Sheet {
        title: format!(
            "{} {}",
            if o.glued { "Glued" } else { "Spaced" },
            if o.map.is_some() {
                "street map"
            } else if o.import.is_some() {
                "piece of your own"
            } else if o.landscape {
                "landscape scene"
            } else if o.maze {
                "maze stack"
            } else if o.multigrid {
                "quasicrystal stack"
            } else if o.reaction.is_some() {
                "reaction–diffusion stack"
            } else if o.lsystem.is_some() {
                "L-system wreath stack"
            } else if o.knot {
                "Celtic knot stack"
            } else if o.tracery {
                "rose window stack"
            } else if o.deco {
                "art deco sunburst stack"
            } else if o.hyperbolic {
                "hyperbolic tiling stack"
            } else if o.growth {
                "organic growth stack"
            } else if o.isohedral {
                "isohedral tessellation stack"
            } else if o.regionfill {
                "region fill stack"
            } else if o.kolam {
                "kolam stack"
            } else if o.photo.is_some() {
                "photo stack"
            } else if o.topo {
                "topographic relief"
            } else if o.vortex {
                "vortex"
            } else if o.aligned {
                "aligned mandala"
            } else if o.rosette {
                "rosette mandala"
            } else if o.islamic {
                "Islamic star mandala"
            } else if o.sunflower {
                "sunflower mandala"
            } else if o.guilloche {
                "guilloché mandala"
            } else if o.apollonian {
                "Apollonian mandala"
            } else if o.doyle {
                "Doyle mandala"
            } else if o.bokeh {
                "bokeh piece"
            } else if o.kumiko.is_some() {
                "kumiko piece"
            } else if o.moire.is_some() {
                "moiré stack"
            } else if o.fractal.is_some() {
                "fractal piece"
            } else if o.opart {
                "op-art piece"
            } else if o.julia.is_some() {
                "Julia tunnel"
            } else if o.chladni {
                "Chladni stack"
            } else if o.folk.is_some() {
                "folk paper-cut tunnel"
            } else if o.shape.is_some() {
                "shape tunnel"
            } else if o.ripple.is_some() {
                "ripple stack"
            } else if o.voronoi {
                "Voronoi mandala"
            } else {
                "mandala"
            }
        ),
        summary: format!(
            "{}, {n} layers, {}",
            o.silhouette
                .as_ref()
                .map(|(_, w, h, _)| format!("{} × {} mm shape", mm(*w), mm(*h)))
                .unwrap_or_else(|| o.rect.map_or_else(
                    || format!("{} mm round", mm(o.diameter)),
                    |(w, h, _)| format!("{} × {} mm", mm(w), mm(h))
                )),
            assembly_words(o)
        ) + &o
            .map
            .as_ref()
            .map_or_else(String::new, |(credit, _)| format!(". {credit}")),
        bom: bom.clone(),
        side: ll_engine::export::side(&p, o.thickness),
        woods: (stock.woods().iter())
            .map(|m| ll_export::assembly::Wood::of(m, &cutter))
            .collect(),
        cutter,
        files: files
            .iter()
            .map(|f| ll_export::assembly::CutFile {
                name: f.name.clone(),
                contents: f.contents.clone(),
                time: f.time.clone(),
            })
            .collect(),
        total_time: total_time.clone(),
        layers: p
            .layers
            .iter()
            .enumerate()
            .map(|(i, l)| ll_export::assembly::StackLayer {
                number: u32::try_from(i + 1).unwrap_or(0),
                role: match l.role {
                    LayerRole::Back => "Back",
                    LayerRole::Body => "Middle",
                    LayerRole::Front => "Front",
                }
                .to_owned(),
                pattern: ll_gen::words::layer_in_full(l),
                wood: stock.of_layer()[i],
            })
            .collect(),
        steps: assembly.clone(),
        glue_maps: ll_engine::export::glue_maps(&p, &eval),
        finish: stock
            .stain()
            .and_then(|f| ll_export::assembly::finish_plan(f, n))
            .unwrap_or_default(),
        spaced: !o.glued,
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        engine: ll_engine::fingerprint::fingerprint_hex8(),
    });
    Ok(Outcome {
        sheets: files,
        report,
        assembly,
        total_time,
        assembly_html: html,
        prints,
    })
}

/// `--sheet WxH` in mm (e.g. `304.8x304.8`, `600x140` for a board).
pub(crate) fn sheet(val: Option<&String>) -> Result<(i32, i32), String> {
    let bad = || "--sheet needs WIDTHxHEIGHT in mm, e.g. 600x140".to_owned();
    let v = val.ok_or_else(bad)?;
    let (w, h) = v.split_once(['x', 'X']).ok_or_else(bad)?;
    let w = ll_model::calibration::parse_mm(w).map_err(|_| bad())?;
    let h = ll_model::calibration::parse_mm(h).map_err(|_| bad())?;
    if w < 50_000 || h < 50_000 {
        return Err("--sheet: each side must be at least 50 mm".to_owned());
    }
    Ok((w, h))
}

/// Parses options over the defaults; returns (options, output folder).
/// The layers of a drawing, and what there's to say about them.
type Drawn = (Vec<DrawnLayer>, Vec<String>);

/// The drawing in `files` (each one's name and text), to be made `across` µm
/// wide.
fn drawing(
    files: &[(String, String)],
    dpi: Option<Dpi>,
    across: Option<i32>,
) -> Result<Drawn, String> {
    let read = |larger: f64| -> Result<(Drawn, Option<Dpi>), String> {
        let how = How { dpi, larger };
        let read = if let [(name, text)] = files {
            svg_layers::read(text, name, how)
        } else {
            let files: Vec<(&str, &str)> = files
                .iter()
                .map(|(name, text)| (name.as_str(), text.as_str()))
                .collect();
            svg_layers::read_files(&files, how)
        };
        let read = read.map_err(|e| format!("--import: {e}"))?;
        let mut notes = read.notes;
        let (hidden, shown): (Vec<_>, Vec<_>) = read.layers.into_iter().partition(|l| l.hidden);
        for l in hidden {
            notes.push(format!("{} is hidden in the drawing: left out", l.name));
        }
        let layers = shown.into_iter().map(|l| (l.name, l.rings)).collect();
        Ok(((layers, notes), read.px))
    };
    let ((mut layers, mut notes), px) = read(1.0)?;
    if layers.len() > 12 {
        return Err(format!("--import: {} layers; 12 at most", layers.len()));
    }
    if let Some(across) = across {
        if !(20_000..=600_000).contains(&across) {
            return Err("--size of an --import must be 20–600 mm".to_owned());
        }
        // Its curves as fine as they have to be at that size.
        let own = ll_engine::byo::drawn_size(&layers).map_or(0, |(w, h)| w.max(h));
        let finer = svg_layers::finer(own, across);
        if finer > 1.0 {
            ((layers, notes), _) = read(finer)?;
        }
    } else if let Some(px) = px.filter(|_| dpi.is_none()) {
        let whose = match px {
            Dpi::Css => "",
            Dpi::OldInkscape => ", as Inkscape had it before 0.92",
            Dpi::Illustrator => ", as Illustrator has it",
        };
        notes.push(format!(
            "the drawing's size is in px, taken as {} to the inch{whose} (--import-dpi says otherwise, --size sets how wide the piece is)",
            px.per_inch()
        ));
    }
    Ok((layers, notes))
}

/// The street map from OSM `data` (PLAN M7): its layers into `o.import`,
/// LL Studio's frame, and the credit. The map's centre is `centre` or the
/// middle of the data's bounds, its radius `radius` or half the bounds'
/// shorter side; 2–4 layers. `names` have the roads' names on them.
fn street_map(
    o: &mut Options,
    data: &ll_io::osm::Osm,
    radius: Option<f64>,
    centre: Option<(f64, f64)>,
    names: ll_engine::streetmap::Which,
) -> Result<(), String> {
    let (a, b, c, d) = data.bounds.unwrap_or((0.0, 0.0, 0.0, 0.0));
    let centre = centre.unwrap_or(((a + c) / 2.0, (b + d) / 2.0));
    let half_ns = (c - a) / 2.0 * 110_574.0;
    let half_ew = (d - b) / 2.0 * 111_320.0 * libm::cos(centre.0.to_radians());
    let radius_m = radius.unwrap_or_else(|| half_ns.min(half_ew).max(50.0));
    let rules = o.rules.profiles(o.thickness);
    let wood = rules.as_ref().map_or(Wood::PLY, |p| {
        Wood::of(p.min_width, p.min_gap, p.grain_milli)
    });
    let grain = rules
        .as_ref()
        .map_or(ll_gen::family::Grain::PLY, |p| ll_gen::family::Grain {
            min_width: p.min_width,
            milli: p.grain_milli,
            along_x: p.grain_along_x,
        });
    let (w, h) = o.rect.map_or((o.diameter, 0), |(w, h, _)| (w, h));
    let map = ll_engine::streetmap::Map {
        w,
        h,
        rim: ll_engine::byo::BORDER,
        centre,
        radius_m,
        layers: o.layers.min(4),
        wall: wood.wall,
        min_gap: wood.min_gap,
        grain,
    };
    let made = ll_engine::streetmap::layers(&data.roads, &data.water, &map)?;
    let names = ll_engine::streetmap::street_names(&data.roads, &data.called, names, &made, &map);
    let mut notes = made.notes;
    notes.extend(names.note.clone());
    o.map_names = names;
    if data.broken > 0 {
        notes.push(format!(
            "{} left out: the file doesn't have every point",
            count(data.broken, "way")
        ));
    }
    o.import = Some((made.layers, Vec::new()));
    // With --bridge the roads get bars too, not only the land.
    let bridge = match o.import_opts.bridge {
        ll_engine::byo::Bridge::All => ll_engine::byo::Bridge::All,
        _ => made.bridge,
    };
    o.import_opts = ll_engine::byo::Opts {
        frame: ll_engine::byo::Frame::Border,
        bridge,
        across: None,
    };
    o.map = Some((ll_io::osm::CREDIT.to_owned(), notes));
    Ok(())
}

pub(crate) fn parse(args: &[String]) -> Result<(Options, String), String> {
    let mut o = Options::default();
    let mut dir = ".".to_owned();
    let (mut svg, mut size, mut frame) = (None::<String>, None::<i32>, 18_000);
    let mut fill = false;
    let mut shaped: Option<crate::piece::Shaped> = None;
    let mut imports: Vec<(String, String)> = Vec::new();
    let mut dpi = None;
    let mut osm: Option<ll_io::osm::Osm> = None;
    let (mut osm_radius, mut osm_centre) = (None::<f64>, None::<(f64, f64)>);
    let mut osm_names = ll_engine::streetmap::Which::None;
    let mut i = 0;
    while i < args.len() {
        let name = args[i].as_str();
        let val = args.get(i + 1);
        match name {
            "--layers" => {
                o.layers = val
                    .and_then(|v| v.parse().ok())
                    .filter(|n| (2..=9).contains(n))
                    .ok_or("--layers needs a number from 2 to 9")?;
            }
            "--diameter" => o.diameter = um(val, name)?,
            "--spacers-high" => {
                o.spacers_high = val
                    .and_then(|v| v.parse().ok())
                    .filter(|n| (1..=4).contains(n))
                    .ok_or("--spacers-high needs a number from 1 to 4")?;
            }
            "--thickness" => o.thickness = um(val, name)?,
            "--kerf" => o.rules.kerf = Some(um(val, name)?),
            "--min-width" => o.rules.min_width = Some(um(val, name)?),
            "--min-gap" => o.rules.min_gap = Some(um(val, name)?),
            "--material" => o.rules.material = val.ok_or("--material needs an id")?.clone(),
            "--sheet" => o.stock = sheet(val)?,
            "--print-filament" => {
                o.print_filament = Some(val.ok_or("--print-filament needs a filament")?.to_owned());
            }
            "--bambu-profiles" => {
                o.bambu_profiles = Some(val.ok_or("--bambu-profiles needs a folder")?.to_owned());
            }
            "--grain" => crate::piece::grain(&mut o.rules, val)?,
            "--software" => crate::piece::software(&mut o.rules, val)?,
            "--photo" => {
                let f = val.ok_or("--photo needs a picture (.png or .jpg)")?;
                let (w, h, v) =
                    crate::out::read_photo(f).map_err(|e| format!("--photo {f}: {e}"))?;
                o.photo = Some(
                    ll_gen::topo::Heights::from_samples(w, h, v, ll_gen::photo::PHOTO_MAX)
                        .ok_or_else(|| format!("--photo {f}: the picture is too small"))?
                        .encode(),
                );
                o.photo_path = Some(f.to_owned());
            }
            "--subject" => {
                let f = val.ok_or("--subject needs a mask picture (white the subject)")?;
                let (w, h, v) =
                    crate::out::read_photo(f).map_err(|e| format!("--subject {f}: {e}"))?;
                o.subject = Some(
                    ll_gen::topo::Heights::from_levels(w, h, v, ll_gen::photo::PHOTO_MAX)
                        .ok_or_else(|| format!("--subject {f}: the picture is too small"))?
                        .encode(),
                );
            }
            "--subject-at" | "--subject-not" => {
                let at = val
                    .and_then(|v| {
                        let (a, b) = v.split_once(',')?;
                        Some((a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?))
                    })
                    .filter(|(u, v)| (0.0..=1.0).contains(u) && (0.0..=1.0).contains(v))
                    .ok_or_else(|| {
                        format!(
                            "{name} needs U,V: where on the photo, 0–1 across and down (0.5,0.4)"
                        )
                    })?;
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "0–1 in ten-thousandths"
                )]
                let tt = |x: f64| libm::round(x * 10_000.0) as u16;
                o.subject_clicks
                    .push((tt(at.0), tt(at.1), name == "--subject-at"));
            }
            "--subject-auto" => {
                o.subject_auto = true;
                i += 1;
                continue;
            }
            "--dem" => {
                let f = val.ok_or("--dem needs an elevation grid (.asc, ESRI ASCII)")?;
                let text =
                    crate::out::read_file(f).map_err(|e| format!("couldn't read {f}: {e}"))?;
                let h = ll_gen::topo::Heights::from_asc(&text)
                    .map_err(|e| format!("--dem {f}: {e}"))?;
                o.dem = Some(h.encode());
                // Real ground is cut as a topographic relief.
                o.topo = true;
            }
            "--osm" => {
                let f = val.ok_or("--osm needs an .osm file (openstreetmap.org → Export)")?;
                let text =
                    crate::out::read_file(f).map_err(|e| format!("couldn't read {f}: {e}"))?;
                osm = Some(ll_io::osm::read(&text).map_err(|e| format!("--osm {f}: {e}"))?);
            }
            "--osm-title" => {
                o.map_title = Some(
                    val.ok_or("--osm-title needs the words, e.g. \"Hackney\"")?
                        .clone(),
                );
            }
            "--osm-names" => {
                osm_names = match val.map(String::as_str) {
                    Some("main") => ll_engine::streetmap::Which::Main,
                    Some("all") => ll_engine::streetmap::Which::All,
                    _ => return Err("--osm-names is main (the main roads') or all".to_owned()),
                };
            }
            "--osm-radius" => {
                osm_radius = Some(
                    val.and_then(|v| v.parse::<f64>().ok())
                        .filter(|r| (50.0..=50_000.0).contains(r))
                        .ok_or("--osm-radius needs metres from 50 to 50000")?,
                );
            }
            "--osm-centre" => {
                osm_centre = Some(
                    val.and_then(|v| {
                        let (a, b) = v.split_once(',')?;
                        Some((a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?))
                    })
                    .filter(|(la, lo)| la.abs() <= 85.0 && lo.abs() <= 180.0)
                    .ok_or("--osm-centre needs LAT,LON in degrees, e.g. 51.5074,-0.1278")?,
                );
            }
            "--import" => {
                let f = val.ok_or("--import needs an SVG file")?;
                let text =
                    crate::out::read_file(f).map_err(|e| format!("couldn't read {f}: {e}"))?;
                let name = std::path::Path::new(f)
                    .file_stem()
                    .map_or_else(|| f.clone(), |s| s.to_string_lossy().into_owned());
                imports.push((name, text));
            }
            "--replace-frame" | "--bridge" => {
                if name == "--bridge" {
                    o.import_opts.bridge = ll_engine::byo::Bridge::All;
                } else {
                    o.import_opts.frame = ll_engine::byo::Frame::Border;
                }
                i += 1;
                continue;
            }
            "--import-dpi" => {
                let px = val.and_then(|v| v.parse::<u32>().ok());
                let known = Dpi::ALL.into_iter().find(|d| Some(d.per_inch()) == px);
                dpi = Some(known.ok_or(
                    "--import-dpi is 96 (Inkscape, browsers), 90 (Inkscape before 0.92) or 72 (Illustrator)",
                )?);
            }
            "--outline-svg" => {
                let f = val.ok_or("--outline-svg needs an SVG file")?;
                svg =
                    Some(crate::out::read_file(f).map_err(|e| format!("couldn't read {f}: {e}"))?);
            }
            "--size" => size = Some(um(val, name)?),
            "--frame" => frame = um(val, name)?,
            "--fill" => {
                fill = true;
                i += 1;
                continue;
            }
            "--outline" => match val.map(String::as_str) {
                Some("round") => (o.rect, shaped) = (None, None),
                Some("rect") => {
                    o.rect = Some(o.rect.unwrap_or((o.diameter, o.diameter, 10_000)));
                    shaped = None;
                }
                Some(s @ ("superellipse" | "superformula" | "koch")) => {
                    let mut sh = crate::piece::Shaped::new(s == "superellipse");
                    if let Some(old) = shaped {
                        (sh.exponent, sh.sf, sh.koch) = (old.exponent, old.sf, old.koch);
                    }
                    if s == "koch" {
                        sh.koch = Some(sh.koch.unwrap_or(3));
                    } else {
                        sh.koch = None;
                    }
                    shaped = Some(sh);
                    if s == "superellipse" {
                        o.rect = Some(o.rect.unwrap_or((o.diameter, o.diameter, 10_000)));
                    }
                }
                _ => {
                    return Err(
                        "--outline must be round, rect, superellipse, superformula or koch"
                            .to_owned(),
                    );
                }
            },
            "--exponent" | "--m" | "--n1" | "--n2" | "--n3" | "--depth" => {
                let sh =
                    shaped.get_or_insert_with(|| crate::piece::Shaped::new(name == "--exponent"));
                sh.option(name, val)?;
            }
            "--width" => {
                let v = um(val, name)?;
                let r = o.rect.get_or_insert((v, v, 10_000));
                r.0 = v;
            }
            "--height" => {
                let v = um(val, name)?;
                let r = o.rect.get_or_insert((v, v, 10_000));
                r.1 = v;
            }
            "--corner" => {
                let v = um(val, name)?;
                let r = o.rect.get_or_insert((o.diameter, o.diameter, v));
                r.2 = v;
            }
            "--finish" => {
                let v = val.ok_or("--finish needs tunnel, ombre, alternate or none")?;
                if ll_export::assembly::finish_plan(v, 2).is_none() {
                    return Err("--finish must be tunnel, ombre, alternate or none".to_owned());
                }
                o.finish = Some(v.clone());
            }
            "--style" => match val.map(String::as_str) {
                Some(
                    st @ ("lace" | "vortex" | "aligned" | "rosette" | "islamic" | "voronoi"
                    | "sunflower" | "guilloche" | "apollonian" | "kumiko" | "moire"
                    | "fractal" | "opart" | "doyle" | "bokeh" | "julia" | "chladni"
                    | "ripple" | "shape" | "landscape" | "maze" | "quasicrystal" | "reaction"
                    | "lsystem" | "knot" | "tracery" | "deco" | "hyperbolic" | "growth"
                    | "isohedral" | "regionfill" | "kolam" | "topo"),
                ) => {
                    o.vortex = st == "vortex";
                    o.aligned = st == "aligned";
                    o.rosette = st == "rosette";
                    o.islamic = st == "islamic";
                    o.voronoi = st == "voronoi";
                    o.sunflower = st == "sunflower";
                    o.guilloche = st == "guilloche";
                    o.apollonian = st == "apollonian";
                    o.kumiko = (st == "kumiko")
                        .then(|| o.kumiko.unwrap_or(ll_gen::kumiko::Pattern::Asanoha));
                    o.moire =
                        (st == "moire").then(|| o.moire.unwrap_or(ll_gen::moire::Form::Lines));
                    o.fractal = (st == "fractal")
                        .then(|| o.fractal.unwrap_or(ll_gen::fractal::Kind::Carpet));
                    o.opart = st == "opart";
                    o.doyle = st == "doyle";
                    o.bokeh = st == "bokeh";
                    o.julia = (st == "julia")
                        .then(|| o.julia.take().unwrap_or_else(|| "rabbit".to_owned()));
                    o.chladni = st == "chladni";
                    o.ripple = (st == "ripple").then(|| o.ripple.unwrap_or(6));
                    o.shape = (st == "shape").then(|| o.shape.take().flatten());
                    o.landscape = st == "landscape";
                    o.maze = st == "maze";
                    o.multigrid = st == "quasicrystal";
                    o.reaction = (st == "reaction")
                        .then(|| o.reaction.unwrap_or(ll_gen::reaction::Preset::Coral));
                    o.knot = st == "knot";
                    o.tracery = st == "tracery";
                    o.deco = st == "deco";
                    o.hyperbolic = st == "hyperbolic";
                    o.growth = st == "growth";
                    o.isohedral = st == "isohedral";
                    o.regionfill = st == "regionfill";
                    o.kolam = st == "kolam";
                    o.topo = st == "topo";
                    o.lsystem = (st == "lsystem")
                        .then(|| o.lsystem.unwrap_or(ll_gen::lsystem::Preset::Tree));
                }
                _ => {
                    return Err(
                        "--style must be lace, vortex, aligned, rosette, islamic, voronoi, sunflower, guilloche, apollonian, doyle, bokeh, kumiko, moire, fractal, opart, julia, chladni, ripple, shape, landscape, maze, quasicrystal, reaction, lsystem, knot, tracery, deco, hyperbolic, growth, isohedral, regionfill, kolam or topo"
                            .to_owned(),
                    );
                }
            },
            "--assembly" => match val.map(String::as_str) {
                Some("spaced") => o.glued = false,
                Some("glued") => o.glued = true,
                _ => return Err("--assembly must be spaced or glued".to_owned()),
            },
            "--out-dir" => dir = val.ok_or("--out-dir needs a folder")?.clone(),
            "--relief" => {
                o.relief = true;
                i += 1;
                continue;
            }
            "--gcode" => match val.and_then(|v| v.parse::<u32>().ok()) {
                Some(s) if (1..=100_000).contains(&s) => o.gcode = Some(s),
                Some(_) => return Err("--gcode S_MAX must be 1–100000 (your $30)".to_owned()),
                None => {
                    o.gcode = Some(1_000);
                    i += 1;
                    continue;
                }
            },
            "--lbrn2" => match val.filter(|v| v.ends_with(".lbrn2")) {
                Some(t) => {
                    let text = crate::out::read_file(t)
                        .map_err(|e| format!("--lbrn2: couldn't read {t}: {e}"))?;
                    o.lbrn2 = Some(Some(text));
                }
                None => {
                    o.lbrn2 = Some(None);
                    i += 1;
                    continue;
                }
            },
            "--tabs" => {
                o.tabs = true;
                i += 1;
                continue;
            }
            "--fence" => {
                o.fence = true;
                i += 1;
                continue;
            }
            "--accept-notes" => {
                o.rules.accept_notes = true;
                i += 1;
                continue;
            }
            "--kumiko" => {
                let v = val.ok_or("--kumiko needs a pattern name")?;
                let k = ll_gen::kumiko::Pattern::parse(v).ok_or_else(|| {
                    format!(
                        "--kumiko must be one of: {}",
                        ll_gen::kumiko::Pattern::NAMES.join(", ")
                    )
                })?;
                // A kumiko pattern is the kumiko style.
                (o.vortex, o.aligned, o.rosette, o.islamic, o.voronoi) =
                    (false, false, false, false, false);
                (o.sunflower, o.guilloche, o.apollonian, o.moire) = (false, false, false, None);
                o.fractal = None;
                o.kumiko = Some(k);
            }
            "--shape" => {
                let v =
                    val.ok_or("--shape needs an expression, e.g. \"polar(6, star(5, 40, 18))\"")?;
                ll_gen::sdf::parse(v).map_err(|e| format!("--shape: {e}"))?;
                // A shape is the shape style.
                (o.vortex, o.aligned, o.rosette, o.islamic, o.voronoi) =
                    (false, false, false, false, false);
                (o.sunflower, o.guilloche, o.apollonian, o.doyle) = (false, false, false, false);
                (o.kumiko, o.moire, o.fractal, o.julia, o.ripple) = (None, None, None, None, None);
                (o.opart, o.bokeh, o.chladni) = (false, false, false);
                o.shape = Some(Some(v.trim().to_owned()));
            }
            "--folk" => {
                let v = val.ok_or("--folk needs a preset")?;
                let p = ll_gen::folk::preset(v.trim()).ok_or_else(|| {
                    format!("--folk must be one of: {}", ll_gen::folk::NAMES.join(", "))
                })?;
                // A folk preset is the shape style.
                (o.vortex, o.aligned, o.rosette, o.islamic, o.voronoi) =
                    (false, false, false, false, false);
                (o.sunflower, o.guilloche, o.apollonian, o.doyle) = (false, false, false, false);
                (o.kumiko, o.moire, o.fractal, o.julia, o.ripple) = (None, None, None, None, None);
                (o.opart, o.bokeh, o.chladni) = (false, false, false);
                o.shape = Some(o.shape.take().flatten());
                o.folk = Some(p.name.to_owned());
            }
            "--texture" => {
                o.texture = Some(
                    val.and_then(|v| ll_gen::texture::Kind::parse(v))
                        .ok_or("--texture must be stipple, halftone or hatch")?,
                );
            }
            "--texture-tone" => {
                o.texture_tone = val
                    .and_then(|v| ll_gen::texture::Tone::parse(v))
                    .ok_or("--texture-tone must be sun, rim, rings or flat")?;
            }
            "--lsystem" => {
                o.lsystem = Some(
                    val.and_then(|v| ll_gen::lsystem::Preset::parse(v))
                        .ok_or("--lsystem must be tree, fern or bush")?,
                );
            }
            "--reaction" => {
                o.reaction = Some(
                    val.and_then(|v| ll_gen::reaction::Preset::parse(v))
                        .ok_or("--reaction must be coral, spots or labyrinth")?,
                );
            }
            "--faceted" | "--no-sun" | "--no-trees" => {
                match name {
                    "--faceted" => o.faceted = true,
                    "--no-sun" => o.sky = Some(ll_gen::recipe::Sky::Empty),
                    _ => o.no_trees = true,
                }
                i += 1;
                continue;
            }
            "--sky" => {
                o.sky = Some(
                    val.and_then(|v| ll_gen::recipe::Sky::named(v))
                        .ok_or("--sky must be sun, rings, moon or empty")?,
                );
            }
            "--trees" => {
                o.trees = Some(
                    val.and_then(|v| ll_gen::landscape::Growth::named(v))
                        .ok_or(
                            "--trees must be firs, forest, broadleaf, cypresses, mixed or plain",
                        )?,
                );
            }
            "--seed" => {
                o.seed = val
                    .and_then(|v| v.parse().ok())
                    .ok_or("--seed needs a whole number")?;
            }
            "--sources" => {
                let k = val
                    .and_then(|v| v.parse().ok())
                    .filter(|n| (1..=12).contains(n))
                    .ok_or("--sources needs a number from 1 to 12")?;
                // A source count is the ripple style.
                (o.vortex, o.aligned, o.rosette, o.islamic, o.voronoi) =
                    (false, false, false, false, false);
                (o.sunflower, o.guilloche, o.apollonian, o.doyle) = (false, false, false, false);
                (o.kumiko, o.moire, o.fractal, o.julia) = (None, None, None, None);
                (o.opart, o.bokeh, o.chladni) = (false, false, false);
                o.ripple = Some(k);
            }
            "--julia" => {
                let v = val.ok_or("--julia needs a preset or x,y, e.g. rabbit or -0.12,0.75")?;
                crate::ornament::check_julia(v)?;
                // A c is the Julia style.
                (o.vortex, o.aligned, o.rosette, o.islamic, o.voronoi) =
                    (false, false, false, false, false);
                (o.sunflower, o.guilloche, o.apollonian, o.doyle) = (false, false, false, false);
                (o.kumiko, o.moire, o.fractal, o.ripple) = (None, None, None, None);
                (o.opart, o.bokeh, o.chladni) = (false, false, false);
                o.julia = Some(v.trim().to_owned());
            }
            "--fractal" => {
                let v = val.ok_or("--fractal needs carpet or triangle")?;
                let k = ll_gen::fractal::Kind::parse(v)
                    .ok_or("--fractal must be carpet or triangle")?;
                // A fractal kind is the fractal style.
                (o.vortex, o.aligned, o.rosette, o.islamic, o.voronoi) =
                    (false, false, false, false, false);
                (o.sunflower, o.guilloche, o.apollonian) = (false, false, false);
                (o.kumiko, o.moire) = (None, None);
                o.fractal = Some(k);
            }
            "--moire" => {
                let v = val.ok_or("--moire needs lines, rings, spokes or waves")?;
                let f = ll_gen::moire::Form::parse(v)
                    .ok_or("--moire must be lines, rings, spokes or waves")?;
                // A grating form is the moiré style.
                (o.vortex, o.aligned, o.rosette, o.islamic, o.voronoi) =
                    (false, false, false, false, false);
                (o.sunflower, o.guilloche, o.apollonian, o.kumiko) = (false, false, false, None);
                o.fractal = None;
                o.moire = Some(f);
            }
            "--region" => {
                let v = val.ok_or("--region needs NAME=FAMILY@LAYER, e.g. head=islamic@5")?;
                let (name, rest) = v
                    .split_once('=')
                    .ok_or("--region needs NAME=FAMILY@LAYER, e.g. head=islamic@5")?;
                let (family, at) = rest.split_once('@').unwrap_or((rest, "front"));
                let known = [
                    "lace",
                    "web",
                    "flower",
                    "rosette",
                    "islamic",
                    "voronoi",
                    "sunflower",
                    "apollonian",
                    "doyle",
                    "dotfield",
                    "kumiko",
                    "moire",
                    "fractal",
                    "checker",
                    "truchet",
                    "penrose",
                    "flow",
                    "solid",
                ];
                if !known.contains(&family) {
                    return Err(format!(
                        "--region: the family must be one of {}",
                        known.join(", ")
                    ));
                }
                let at = if at == "front" {
                    0
                } else {
                    at.parse::<usize>()
                        .ok()
                        .filter(|&k| k >= 1)
                        .ok_or("--region: LAYER is a layer number (1 = back) or `front`")?
                };
                o.region_fills
                    .push((name.to_owned(), family.to_owned(), at));
            }
            "--print-layer" => {
                let v = val
                    .ok_or("--print-layer needs N or N=FILAMENT, e.g. 3 or front=PLA Basic Red")?;
                let (n, f) = v
                    .split_once('=')
                    .map_or((v.as_str(), None), |(n, f)| (n, Some(f.to_owned())));
                let n = if n == "front" {
                    0
                } else {
                    n.parse::<usize>()
                        .ok()
                        .filter(|&k| k >= 1)
                        .ok_or("--print-layer: N is a layer number (1 = back) or `front`")?
                };
                o.print_layers.push((n, f));
            }
            "--layer-material" => {
                let v = val.ok_or("--layer-material needs N=ID, e.g. front=walnut-3mm-20w")?;
                let (n, id) = v.split_once('=').ok_or(
                    "--layer-material needs N=ID, e.g. 7=walnut-3mm-20w or front=walnut-3mm-20w",
                )?;
                let n = if n == "front" {
                    0
                } else {
                    n.parse::<usize>()
                        .ok()
                        .filter(|&k| k >= 1)
                        .ok_or("--layer-material: N is a layer number (1 = back) or `front`")?
                };
                o.layer_materials.push((n, id.to_owned()));
            }
            "--through-dots" => {
                o.through_dots = true;
                i += 1;
                continue;
            }
            "--backlit" => {
                o.backlit = true;
                i += 1;
                continue;
            }
            "--combs" => {
                o.combs = true;
                i += 1;
                continue;
            }
            "--filament-price" => {
                let v = val.ok_or(
                    "--filament-price needs a price per kg, e.g. \"Bambu PLA Basic=19.99\"",
                )?;
                ll_print::estimate::parse_prices(v).map_err(|e| format!("--filament-price {e}"))?;
                if !o.filament_prices.is_empty() {
                    o.filament_prices.push(';');
                }
                o.filament_prices.push_str(v);
            }
            "--crush-ribs" => {
                o.crush_ribs = true;
                i += 1;
                continue;
            }
            "--printed-diffuser" => {
                o.printed_diffuser = true;
                i += 1;
                continue;
            }
            "--back-wash" => {
                let id = val.ok_or("--back-wash needs a strip, e.g. btf-ws2812b-eco-60-ip30, or its width, e.g. 10mm")?;
                if ll_model::led::strip(id).is_none() && custom_width(id).is_none() {
                    return Err(format!(
                        "--back-wash: no strip {id:?}; give a preset (`ll-cli led-strips`) or the strip's width, e.g. 10mm"
                    ));
                }
                o.back_wash = Some(id.trim().to_lowercase());
            }
            "--front-wash" => {
                let id = val.ok_or("--front-wash needs a strip, e.g. btf-ws2812b-eco-60-ip30, or its width, e.g. 10mm")?;
                if ll_model::led::strip(id).is_none() && custom_width(id).is_none() {
                    return Err(format!(
                        "--front-wash: no strip {id:?}; give a preset (`ll-cli led-strips`) or the strip's width, e.g. 10mm"
                    ));
                }
                o.front_wash = Some(id.trim().to_lowercase());
            }
            "--front-ring" => {
                let id = val.ok_or("--front-ring needs a strip, e.g. btf-ws2812b-eco-60-ip30, or its width, e.g. 10mm")?;
                if ll_model::led::strip(id).is_none() && custom_width(id).is_none() {
                    return Err(format!(
                        "--front-ring: no strip {id:?}; give a preset (`ll-cli led-strips`) or the strip's width, e.g. 10mm"
                    ));
                }
                o.front_ring = Some(id.trim().to_lowercase());
            }
            "--backlight" => {
                let id = val.ok_or("--backlight needs a strip, e.g. btf-ws2812b-eco-60-ip30")?;
                let st = ll_model::led::strip(id).ok_or_else(|| {
                    format!("--backlight: no strip {id:?}; `ll-cli led-strips` lists them")
                })?;
                if st.per_metre == 0 {
                    return Err("--backlight needs a strip with LEDs per metre".to_owned());
                }
                o.backlight = Some(st.id.to_owned());
            }
            "--baffles" => {
                o.baffles = true;
                i += 1;
                continue;
            }
            "--ring-grooves" => {
                o.ring_grooves = true;
                i += 1;
                continue;
            }
            "--backlight-distance" => {
                let t = crate::piece::um(val, name)?;
                if !ll_model::project::BACKLIGHT_DISTANCE_RANGE.contains(&t) {
                    return Err("--backlight-distance must be 5 to 60 mm".to_owned());
                }
                o.backlight_distance = Some(t);
            }
            "--ring-standoff" => {
                let t = crate::piece::um(val, name)?;
                if !ll_model::project::RING_STANDOFF_RANGE.contains(&t) {
                    return Err("--ring-standoff must be 3 to 30 mm".to_owned());
                }
                o.ring_standoff = Some(t);
            }
            "--wled-board" => {
                let id = val.ok_or("--wled-board needs a board, e.g. esp32s3")?;
                let c = ll_model::led::controller(id).ok_or_else(|| {
                    format!(
                        "--wled-board: no board {id:?}; one of {}",
                        ll_model::led::CONTROLLERS
                            .iter()
                            .map(|c| c.id)
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                })?;
                o.wled_board = Some(c.id.to_owned());
            }
            "--comb-fit" => {
                let v = val.ok_or("--comb-fit needs a value in mm, e.g. 0.1 or -0.05")?;
                let (neg, digits) = v
                    .strip_prefix('-')
                    .map_or((false, v.as_str()), |d| (true, d));
                let t = crate::piece::um(Some(&digits.to_owned()), "--comb-fit")?;
                let t = if neg { -t } else { t };
                if !(-200..=1_000).contains(&t) {
                    return Err("--comb-fit must be −0.2 to 1 mm".to_owned());
                }
                o.comb_fit = t;
                o.comb_fit_given = true;
            }
            "--layer-thickness" => {
                let v = val.ok_or("--layer-thickness needs N=MM, e.g. 3=3.2")?;
                let (n, mm) = v
                    .split_once('=')
                    .ok_or("--layer-thickness needs N=MM, e.g. 3=3.2 or front=2.9")?;
                let n = if n == "front" {
                    0
                } else {
                    n.parse::<usize>()
                        .ok()
                        .filter(|&k| k >= 1)
                        .ok_or("--layer-thickness: N is a layer number (1 = back) or `front`")?
                };
                let t = crate::piece::um(Some(&mm.to_owned()), "--layer-thickness")?;
                o.layer_thickness.push((n, t));
            }
            "--layer-gap" => {
                let v = val.ok_or("--layer-gap needs N=MM, e.g. 1=12")?;
                let (n, mm) = v
                    .split_once('=')
                    .ok_or("--layer-gap needs N=MM, e.g. 1=12")?;
                let n = n.parse::<usize>().ok().filter(|&k| k >= 1).ok_or(
                    "--layer-gap: N is a gap number (1 = between layers 1 and 2, the back two)",
                )?;
                let g = crate::piece::um(Some(&mm.to_owned()), "--layer-gap")?;
                if !(1_000..=100_000).contains(&g) {
                    return Err("--layer-gap: a gap is 1–100 mm".to_owned());
                }
                o.layer_gaps.push((n, g));
            }
            "--led-ring" => {
                let v = val.ok_or("--led-ring needs N=STRIP, e.g. 1=ws2812b-60 or all=cob-8mm")?;
                let (n, id) = v
                    .split_once('=')
                    .ok_or("--led-ring needs N=STRIP, e.g. 1=ws2812b-60 or all=cob-8mm")?;
                let n = if n == "all" {
                    0
                } else {
                    n.parse::<usize>().ok().filter(|&k| k >= 1).ok_or(
                        "--led-ring: N is a gap number (1 = between layers 1 and 2) or `all`",
                    )?
                };
                if ll_model::led::strip(id).is_none() && custom_width(id).is_none() {
                    return Err(format!(
                        "--led-ring: no strip {id:?}; give a preset (`ll-cli led-strips` lists them) or the strip's width, e.g. 12.5mm (2–40 mm)"
                    ));
                }
                o.led_rings.push((n, id.trim().to_lowercase()));
            }
            "--led-clearance" => {
                let c = crate::piece::um(val, "--led-clearance")?;
                if !ll_model::led::CLEARANCE_RANGE.contains(&c) {
                    return Err("--led-clearance is 0–10 mm".to_owned());
                }
                o.led_clearance = Some(c);
            }
            "--ring-frame" => {
                o.frame = true;
                i += 1;
                continue;
            }
            "--frame-back" => {
                o.frame_back = true;
                i += 1;
                continue;
            }
            "--diffuser-thickness" => {
                let t = crate::piece::um(val, "--diffuser-thickness")?;
                if !(400..=2_000).contains(&t) {
                    return Err("--diffuser-thickness must be 0.4 to 2 mm".to_owned());
                }
                o.diffuser_thickness = Some(t);
            }
            "--printed-frame" => {
                o.printed_frame = true;
                i += 1;
                continue;
            }
            "--frame-joint" => {
                let t = crate::piece::um(val, "--frame-joint")?;
                if !ll_print::frame::JOINT_RANGE.contains(&t) {
                    return Err("--frame-joint must be 0.05 to 0.5 mm".to_owned());
                }
                o.frame_joint = Some(t);
            }
            "--frame-chamfer" => {
                let t = crate::piece::um(val, "--frame-chamfer")?;
                if !ll_print::frame::CHAMFER_RANGE.contains(&t) {
                    return Err("--frame-chamfer must be 0.4 to 3 mm".to_owned());
                }
                o.frame_chamfer = Some(t);
            }
            "--frame-wall" => {
                let t = crate::piece::um(val, "--frame-wall")?;
                if !ll_print::frame::WALL_RANGE.contains(&t) {
                    return Err("--frame-wall must be 6 to 20 mm".to_owned());
                }
                o.frame_wall = Some(t);
            }
            "--insert-hole" => {
                let t = crate::piece::um(val, "--insert-hole")?;
                if !ll_print::frame::INSERT_HOLE_RANGE.contains(&t) {
                    return Err("--insert-hole must be 3.8 to 4.4 mm".to_owned());
                }
                o.insert_hole = Some(t);
            }
            "--printed-jig" => {
                o.printed_jig = true;
                i += 1;
                continue;
            }
            "--printed-keyhole" => {
                o.printed_keyhole = true;
                i += 1;
                continue;
            }
            "--bambu-project" => {
                o.bambu_project = true;
                i += 1;
                continue;
            }
            "--depth-planes" => match val.filter(|v| !v.starts_with("--")) {
                Some(model) => o.depth = Some(Some(model.to_owned())),
                None => {
                    o.depth = Some(None);
                    i += 1;
                    continue;
                }
            },
            "--slice" => match val.filter(|v| !v.starts_with("--")) {
                Some(exe) => o.slice = Some(Some(exe.to_owned())),
                None => {
                    o.slice = Some(None);
                    i += 1;
                    continue;
                }
            },
            "--no-offcuts" => {
                o.no_offcuts = true;
                i += 1;
                continue;
            }
            other => return Err(format!("unknown option `{other}`")),
        }
        i += 2;
    }
    // Bring-your-own layers: one file's layers, or a file per layer.
    if !imports.is_empty() {
        o.import = Some(drawing(&imports, dpi, size)?);
        o.import_opts.across = size;
    } else if dpi.is_some() {
        return Err("--import-dpi goes with --import".to_owned());
    }
    // A landscape is stained atmospherically unless told otherwise: the
    // sky clear, each ridge darker toward the front (v2.1 §8.2), so the
    // far ridges read as distant.
    if o.landscape && o.finish.is_none() {
        o.finish = Some("ombre".to_owned());
    }
    let scene = o.faceted || o.sky.is_some() || o.trees.is_some() || o.no_trees;
    if !o.landscape && (scene || o.seed != 1) {
        return Err(
            "--faceted, --sky, --no-sun, --trees, --no-trees and --seed go with --style landscape"
                .to_owned(),
        );
    }
    if o.trees.is_some() && o.no_trees {
        return Err("--trees and --no-trees don't go together".to_owned());
    }
    let framed = o.import_opts.frame == ll_engine::byo::Frame::Border;
    if o.import.is_none() && framed {
        return Err("--replace-frame goes with --import".to_owned());
    }
    let bridged = o.import_opts.bridge != ll_engine::byo::Bridge::None;
    if o.import.is_none() && osm.is_none() && bridged {
        return Err("--bridge goes with --import or --osm".to_owned());
    }
    let named = osm_names != ll_engine::streetmap::Which::None;
    let placed = osm_radius.is_some() || osm_centre.is_some();
    if osm.is_none() && (placed || o.map_title.is_some() || named) {
        return Err(
            "--osm-radius, --osm-centre, --osm-title and --osm-names go with --osm".to_owned(),
        );
    }
    if let Some(data) = osm {
        if o.import.is_some() {
            return Err("--osm and --import each bring their own layers: give one".to_owned());
        }
        street_map(&mut o, &data, osm_radius, osm_centre, osm_names)?;
    }
    if o.import.is_some() && o.map.is_none() && (svg.is_some() || o.rect.is_some()) {
        return Err(
            "--import brings its own outline: leave out --outline-svg and --width/--height"
                .to_owned(),
        );
    }
    // A back panel goes on the ring frame, or on the printed frame.
    if o.frame_back && !o.printed_frame {
        o.frame = true;
    }
    if o.insert_hole.is_some() && !(o.printed_frame && o.frame_back) {
        return Err(
            "--insert-hole sizes the printed frame's insert pockets: it needs --printed-frame --frame-back"
                .to_owned(),
        );
    }
    if o.frame_chamfer.is_some() && !o.printed_frame {
        return Err(
            "--frame-chamfer bevels the printed frame's front edge: it needs --printed-frame"
                .to_owned(),
        );
    }
    if o.frame_wall.is_some() && !o.printed_frame {
        return Err(
            "--frame-wall sets the printed frame's walls: it needs --printed-frame".to_owned(),
        );
    }
    if o.frame_joint.is_some() && !o.printed_frame {
        return Err(
            "--frame-joint sets the split printed frame's joints: it needs --printed-frame"
                .to_owned(),
        );
    }
    if o.printed_frame && (o.frame || o.backlit) {
        return Err(
            "--printed-frame is a frame of its own: not with --ring-frame or --backlit".to_owned(),
        );
    }
    if o.printed_jig && !(o.fence && o.glued) {
        return Err("--printed-jig goes with --fence on a glued piece".to_owned());
    }
    if let Some(model) = &o.depth {
        let Some(photo) = o.photo_path.as_deref() else {
            return Err(
                "--depth-planes lays a --photo out by depth: it goes with --photo".to_owned(),
            );
        };
        o.depth_map = Some(crate::out::depth_map(photo, model.as_deref())?);
    }
    if !o.subject_clicks.is_empty() || o.subject_auto {
        let Some(photo) = o.photo_path.as_deref() else {
            return Err(
                "--subject-at, --subject-not and --subject-auto pick a --photo's subject: they go with --photo".to_owned(),
            );
        };
        if o.subject.is_some() {
            return Err("--subject gives the subject as a mask: not with --subject-at, --subject-not or --subject-auto".to_owned());
        }
        o.subject = Some(crate::out::subject_map(
            photo,
            &o.subject_clicks,
            o.depth_map.as_deref(),
        )?);
    }
    if o.slice.is_some() && !o.bambu_project {
        return Err("--slice slices the Bambu projects: it goes with --bambu-project".to_owned());
    }
    if o.bambu_profiles.is_some() && !o.bambu_project && o.print_filament.is_none() {
        return Err("--bambu-profiles goes with --bambu-project or --print-filament".to_owned());
    }
    if o.printed_keyhole && !o.frame_back {
        return Err("--printed-keyhole goes on the --frame-back panel".to_owned());
    }
    if o.diffuser_thickness.is_some() && !o.printed_diffuser {
        return Err("--diffuser-thickness is for a --printed-diffuser".to_owned());
    }
    if o.back_wash.is_some() && !o.printed_frame {
        return Err("--back-wash goes on a --printed-frame's walls".to_owned());
    }
    if o.front_wash.is_some() && !o.printed_frame {
        return Err("--front-wash goes under a --printed-frame's lip".to_owned());
    }
    if o.ring_grooves && (!o.printed_frame || o.led_rings.is_empty()) {
        return Err(
            "--ring-grooves holds --led-ring strips in a --printed-frame's walls".to_owned(),
        );
    }
    if o.baffles && o.backlight.is_none() {
        return Err("--baffles go between a --backlight light board's LEDs".to_owned());
    }
    if o.backlight_distance.is_some() && o.backlight.is_none() {
        return Err("--backlight-distance sets a --backlight light board's distance".to_owned());
    }
    if o.ring_standoff.is_some() && o.front_ring.is_none() {
        return Err("--ring-standoff sets a --front-ring's distance behind its band".to_owned());
    }
    if o.front_ring.is_some() && !o.printed_frame {
        return Err("--front-ring goes in a --printed-frame's walls".to_owned());
    }
    if o.front_ring.is_some() && o.front_wash.is_some() {
        return Err("--front-ring and --front-wash both light the front: pick one".to_owned());
    }
    if o.backlight.is_some() && !o.backlit {
        return Err("--backlight puts a light board behind a --backlit piece".to_owned());
    }
    if o.printed_diffuser && !o.backlit {
        return Err("--printed-diffuser is for a --backlit piece".to_owned());
    }
    if o.combs && o.glued {
        return Err("--combs hold spaced layers; a glued mandala needs none".to_owned());
    }
    if o.combs && o.frame {
        return Err("--combs stand where the ring frame goes: use one or the other".to_owned());
    }
    if (!o.layer_thickness.is_empty() || o.comb_fit_given || o.crush_ribs) && !o.combs {
        return Err(
            "--layer-thickness, --comb-fit and --crush-ribs set comb slots: they need --combs"
                .to_owned(),
        );
    }
    if svg.is_none() && !o.region_fills.is_empty() {
        return Err(
            "--region needs --outline-svg (the regions are tagged shapes in it)".to_owned(),
        );
    }
    if let Some(sh) = shaped {
        // A superellipse or superformula outline, as a silhouette: the
        // pattern clipped to it inside a solid frame.
        if svg.is_some() || fill {
            return Err("a shaped --outline can't take --outline-svg or --fill".to_owned());
        }
        if !(18_000..=40_000).contains(&frame) {
            return Err("--frame must be 18–40 mm (it hides the spacers)".to_owned());
        }
        let size = size.unwrap_or(240_000);
        if !(80_000..=400_000).contains(&size) {
            return Err("--size must be 80–400 mm".to_owned());
        }
        let (w, h) = o.rect.map_or((size, size), |(w, h, _)| (w, h));
        let (pts, w, h) = sh.points(w, h, size)?;
        o.silhouette = Some((pts, w, h, frame));
        o.rect = None;
    }
    if fill {
        // The pattern edge to edge in the rectangle, inside a solid frame.
        if o.rect.is_none() {
            return Err("--fill needs --outline rect".to_owned());
        }
        if svg.is_some() {
            return Err("--fill is for --outline rect, not --outline-svg".to_owned());
        }
        if !(18_000..=40_000).contains(&frame) {
            return Err("--frame must be 18–40 mm (it hides the spacers)".to_owned());
        }
        o.fill = Some(frame);
    }
    if let Some(text) = &svg {
        let size = size.unwrap_or(200_000);
        if !(80_000..=400_000).contains(&size) {
            return Err("--size must be 80–400 mm".to_owned());
        }
        if !(18_000..=40_000).contains(&frame) {
            return Err("--frame must be 18–40 mm (it hides the spacers)".to_owned());
        }
        let ((pts, w, h), regions) =
            ll_io::svg_import::silhouette_regions(text, size).map_err(|e| e.to_string())?;
        for (name, _, _) in &o.region_fills {
            if !regions.iter().any(|(id, _)| id == name) {
                let mut ids: Vec<&str> = regions.iter().map(|(id, _)| id.as_str()).collect();
                ids.dedup();
                return Err(format!(
                    "--region: the shape has no region `{name}` (its tagged shapes: {})",
                    if ids.is_empty() {
                        "none".to_owned()
                    } else {
                        ids.join(", ")
                    }
                ));
            }
        }
        o.silhouette = Some((pts, w, h, frame));
        o.regions = regions;
        return Ok((o, dir));
    }
    if let Some((w, h, r)) = o.rect {
        if !(120_000..=290_000).contains(&w.min(h)) || w.max(h) > 400_000 {
            return Err(
                "--width and --height must be 120–400 mm, the shorter at most 290".to_owned(),
            );
        }
        if r > w.min(h) / 2 {
            return Err("--corner can be at most half the shorter side".to_owned());
        }
        o.diameter = w.min(h);
    } else if !(120_000..=290_000).contains(&o.diameter) {
        return Err("--diameter must be between 120 and 290 mm".to_owned());
    }
    if o.folk.is_some() {
        match &o.shape {
            None => {
                return Err(
                    "--folk is a shape tunnel: leave out --style, or give --style shape".to_owned(),
                );
            }
            Some(Some(_)) => {
                return Err("--folk takes the place of --shape: give one or the other".to_owned());
            }
            Some(None) => {}
        }
    }
    Ok((o, dir))
}

/// A wash's ring (its gap unused): a preset strip, or one by its width.
fn wash_ring(id: &str) -> ll_model::led::Ring {
    match ll_model::led::strip(id) {
        Some(st) => ll_model::led::Ring {
            gap: 0,
            strip: st.id.to_owned(),
            width_um: None,
        },
        None => ll_model::led::Ring {
            gap: 0,
            strip: "custom".to_owned(),
            width_um: custom_width(id),
        },
    }
}

/// A custom strip's width from `--led-ring N=WIDTH`: `12.5mm` or `12.5`,
/// µm, within `led::WIDTH_RANGE`.
fn custom_width(s: &str) -> Option<i32> {
    let mm: f64 = s.trim().trim_end_matches("mm").trim().parse().ok()?;
    #[expect(clippy::cast_possible_truncation, reason = "checked range below")]
    let um = (mm * 1_000.0).round() as i32;
    ll_model::led::WIDTH_RANGE.contains(&um).then_some(um)
}

/// `o`'s gap depths and LED rings on `p`, and what came of them as report
/// lines. A ring's gap is made deep enough for its strip unless
/// `--layer-gap` gives it, when a gap too shallow is warned of.
///
/// # Errors
/// A gap number past the stack, or gaps or rings on a glued piece.
pub(crate) fn apply_gaps(p: &mut Piece, o: &Options) -> Result<Vec<String>, String> {
    use ll_model::units::Um;
    if o.layer_gaps.is_empty() && o.led_rings.is_empty() {
        if o.led_clearance.is_some() {
            return Err("--led-clearance goes with --led-ring".to_owned());
        }
        return Ok(Vec::new());
    }
    let ll_model::project::Assembly::Spaced { gap } = p.assembly else {
        return Err("--layer-gap and --led-ring are for spaced pieces".to_owned());
    };
    let gaps = p.layers.len().saturating_sub(1);
    let check = |k: usize, flag: &str| {
        if k > gaps {
            Err(format!(
                "{flag}: there is no gap {k}; a {}-layer piece has gaps 1 to {gaps}",
                p.layers.len()
            ))
        } else {
            Ok(k - 1)
        }
    };
    let mut depth: Vec<i32> = vec![0; gaps];
    for &(k, g) in &o.layer_gaps {
        depth[check(k, "--layer-gap")?] = g;
    }
    let mut notes = Vec::new();
    let mut rings = Vec::new();
    if let Some(c) = o.led_clearance {
        p.make.led_clearance_um = Some(c);
    }
    let clearance = p.make.led_clearance();
    for (k, id) in &o.led_rings {
        let ring = |gap: u32| match ll_model::led::strip(id) {
            Some(st) => ll_model::led::Ring {
                gap,
                strip: st.id.to_owned(),
                width_um: None,
            },
            None => ll_model::led::Ring {
                gap,
                strip: "custom".to_owned(),
                width_um: custom_width(id),
            },
        };
        let strip = ring(0).strip().ok_or_else(|| format!("no strip {id:?}"))?;
        let at: Vec<usize> = if *k == 0 {
            (0..gaps).collect()
        } else {
            vec![check(*k, "--led-ring")?]
        };
        for g in at {
            let given = o.layer_gaps.iter().any(|&(n, _)| n == g + 1);
            let need = strip.gap_with(clearance);
            if !given {
                depth[g] = depth[g].max(need).max(gap.get());
            } else if depth[g] < need {
                notes.push(format!(
                    "warning: LEDs: gap {} is {} mm, but a ring of {} needs {} mm (the {} mm strip and {} mm each side).",
                    g + 1,
                    ll_export::svg::write::mm(depth[g]),
                    if strip.id == "custom" { "strip" } else { strip.id },
                    ll_export::svg::write::mm(need),
                    ll_export::svg::write::mm(strip.width),
                    ll_export::svg::write::mm(clearance)
                ));
            }
            let g32 = u32::try_from(g).unwrap_or(0);
            rings.retain(|r: &ll_model::led::Ring| r.gap != g32);
            rings.push(ring(g32));
        }
    }
    rings.sort_by_key(|r| r.gap);
    p.gaps = depth
        .iter()
        .map(|&g| Um::new_checked(i64::from(g)).unwrap_or(Um::ZERO))
        .collect();
    if p.gaps.iter().all(|g| g.get() == 0) {
        p.gaps.clear();
    }
    p.make.led_rings = rings;
    notes.push(format!(
        "info: gaps: {} mm, back to front{}.",
        p.gap_list()
            .iter()
            .map(|&g| ll_export::svg::write::mm(g))
            .collect::<Vec<_>>()
            .join(", "),
        if p.make.led_rings.is_empty() {
            String::new()
        } else {
            format!(
                "; LED rings in gap{} {}",
                if p.make.led_rings.len() == 1 { "" } else { "s" },
                p.make
                    .led_rings
                    .iter()
                    .map(|r| match r.width_um {
                        Some(w) =>
                            format!("{} ({} mm strip)", r.gap + 1, ll_export::svg::write::mm(w)),
                        None => format!("{} ({})", r.gap + 1, r.strip),
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
    ));
    Ok(notes)
}

/// Every 3MF in `prints` turned into a Bambu project (`ll_print::bambu`),
/// its settings resolved from Bambu Studio's own presets (in `profiles`,
/// else where Bambu Studio keeps them), with a report line naming each
/// file's presets.
///
/// # Errors
/// When Bambu Studio's presets aren't found or lack one we need, or a file
/// uses a filament that isn't built in.
fn bambu_projects(
    prints: &mut [(String, Vec<u8>)],
    report: &mut Vec<String>,
    profiles: Option<&str>,
    structural: &ll_print::printer::Filament,
) -> Result<(), String> {
    use ll_print::bambu_settings::{Kind, Slot, project_settings};
    use ll_print::printer::{Filament, X2D};
    let dirs = profiles.map_or_else(ll_io::bambu::default_dirs, |p| vec![p.into()]);
    let presets = ll_io::bambu::Presets::find(&dirs).ok_or_else(|| {
        format!(
            "--bambu-project reads Bambu Studio's own presets, and found none in {}: install Bambu Studio, or give --bambu-profiles the folder that holds BBL.json",
            dirs.iter()
                .map(|d| d.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )
    })?;
    let read = |k: Kind, n: &str| presets.read(k.folder(), n);
    for (name, bytes) in prints.iter_mut().filter(|(n, _)| n.ends_with(".3mf")) {
        let slots = ll_print::bambu::slots(bytes)?
            .iter()
            .map(|s| {
                let f = Filament::named(&s.name)
                    .or_else(|| (structural.name == s.name).then(|| structural.clone()))
                    .ok_or_else(|| format!("{name}: no Bambu preset for {:?}", s.name))?;
                Ok(Slot {
                    preset: f.preset(&X2D),
                    colour: f.colour,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let settings = project_settings(
            &read,
            X2D.preset,
            X2D.process,
            &slots,
            ll_print::bambu::STUDIO_VERSION,
        )
        .map_err(|e| format!("{name}: {e}"))?;
        let (project, _) = ll_print::bambu::project(bytes, Some(&settings))?;
        *bytes = project;
        report.push(format!(
            "info: {name}: a Bambu Studio project for the {} with \"{}\" and {} (presets {} from {}).",
            X2D.preset,
            X2D.process,
            slots
                .iter()
                .zip(1..)
                .map(|(s, k)| format!("filament {k} \"{}\"", s.preset))
                .collect::<Vec<_>>()
                .join(", "),
            presets.version(),
            presets.dirs().first().map_or(String::new(), |d| d.display().to_string())
        ));
    }
    Ok(())
}

/// Our print-time estimate for `name` beside Bambu Studio's slice: PLAN
/// §13 9 asks ours to be within ±30 % of it, and a warning says when it
/// isn't.
fn estimate_line(name: &str, mine: f64, theirs: u64) -> String {
    #[expect(clippy::cast_precision_loss, reason = "seconds, far under 2^52")]
    let t = theirs as f64;
    let off = if t > 0.0 { (mine - t) / t * 100.0 } else { 0.0 };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a print's seconds, never negative"
    )]
    let ours = ll_io::slicer::hours(libm::round(mine.max(0.0)) as u64);
    if off.abs() <= 30.0 {
        format!(
            "info: {name}: our estimate was {ours}, {off:+.0} % from Bambu Studio's (within ±30 %)."
        )
    } else {
        format!(
            "warning: {name}: our estimate was {ours}, {off:+.0} % from Bambu Studio's; go by Bambu Studio's (ours should be within ±30 %; please report it)."
        )
    }
}

/// Every Bambu project in `prints` sliced by the owner's Bambu Studio
/// (`ll_io::slicer`), its plates' predicted times and filament reported:
/// exact where the app's own figures are estimates (PLAN §9.2, item 4).
/// The projects go to a scratch folder, Bambu Studio slices them there,
/// and the folder is removed; the projects written out are unchanged.
#[expect(
    clippy::disallowed_methods,
    reason = "the shell runs the owner's Bambu Studio on projects in a scratch folder"
)]
fn slice_projects(
    prints: &[(String, Vec<u8>)],
    ours: &BTreeMap<String, f64>,
    report: &mut Vec<String>,
    exe: Option<&str>,
) -> Result<(), String> {
    use ll_io::slicer;
    let candidates = exe.map_or_else(slicer::default_executables, |e| vec![e.into()]);
    let program = slicer::find(&candidates).ok_or_else(|| match exe {
        Some(e) => format!("--slice: {e} isn't a file"),
        None => "--slice runs Bambu Studio, and didn't find it where it's usually installed: give --slice its program's path".to_owned(),
    })?;
    let dir = std::env::temp_dir().join(format!("ll-cli-slice-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("--slice: {}: {e}", dir.display()))?;
    let result = (|| {
        for (k, (name, bytes)) in prints
            .iter()
            .filter(|(n, _)| n.ends_with(".3mf"))
            .enumerate()
        {
            let input = dir.join(format!("in{k}.3mf"));
            let output = dir.join(format!("out{k}.3mf"));
            std::fs::write(&input, bytes)
                .map_err(|e| format!("--slice: {}: {e}", input.display()))?;
            let run = std::process::Command::new(&program)
                .args(slicer::args(&input, &output))
                .current_dir(&dir)
                .output()
                .map_err(|e| format!("--slice: couldn't run {}: {e}", program.display()))?;
            let sliced = std::fs::read(&output).map_err(|_| {
                let said = String::from_utf8_lossy(&run.stderr);
                let said = said
                    .lines()
                    .rev()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or("");
                format!(
                    "--slice: Bambu Studio didn't slice {name} ({}{}{said})",
                    run.status,
                    if said.is_empty() { "" } else { ": " }
                )
            })?;
            let plates = slicer::plates(&sliced).map_err(|e| format!("--slice: {name}: {e}"))?;
            for p in &plates {
                report.push(format!(
                    "info: {name}: Bambu Studio's slice, plate {}: {}, {:.1} g ({}).",
                    p.index,
                    slicer::hours(p.seconds),
                    p.grams,
                    p.filaments
                        .iter()
                        .map(|f| format!(
                            "{} {} {:.2} m {:.1} g",
                            f.kind, f.colour, f.metres, f.grams
                        ))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            if let Some(&mine) = ours.get(name.as_str()) {
                let theirs: u64 = plates.iter().map(|p| p.seconds).sum();
                report.push(estimate_line(name, mine, theirs));
            }
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_export::svg::lint::lint;
    use ll_export::svg::write::write;

    #[test]
    fn a_five_layer_vortex_cuts_clean() {
        let o = Options {
            layers: 5,
            diameter: 200_000,
            vortex: true,
            ..Options::default()
        };
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().all(|l| l.starts_with("info")),
            "{:?}",
            out.report
        );
        assert_eq!(out.sheets.len(), 5);
        assert!(out.assembly_html.contains("vortex"));
        assert!(out.sheets.iter().all(|s| s.time.starts_with("about")));
        let tabbed = run(&Options {
            tabs: true,
            ..o.clone()
        })
        .unwrap();
        assert!(tabbed.assembly.iter().any(|l| l.starts_with("Tabs:")));
        for s in &tabbed.sheets {
            assert!(ll_export::svg::lint::lint(&ll_export::svg::write::write(&s.doc)).is_empty());
        }
        assert!(out.total_time.starts_with("about"));
    }

    #[test]
    fn a_printed_frame_for_a_small_piece() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (o, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "150",
            "--printed-frame",
        ]))
        .unwrap();
        let out = run(&o).unwrap();
        let names: Vec<&str> = out.prints.iter().map(|p| p.0.as_str()).collect();
        assert_eq!(names, ["frame.3mf", "frame.stl"]);
        assert!(out.assembly.iter().any(|l| l.starts_with("Frame (printed")));
        // No laser rings cut.
        assert!(out.sheets.iter().all(|s| !s.contents.contains("ring")));
        let (big, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "260",
            "--printed-frame",
        ]))
        .unwrap();
        // 260 mm: split, each piece with its own files.
        let out = run(&big).unwrap();
        // The 4 quarters nest on one plate.
        let names: Vec<&str> = out.prints.iter().map(|p| p.0.as_str()).collect();
        let n = names.len() - 1;
        assert!(n >= 3, "{names:?}");
        assert_eq!(names[0], "frame.3mf");
        assert_eq!(names[n], format!("frame_piece_{n}.stl"));
        assert!(
            !out.report.iter().any(|l| l.starts_with("warning: frame")),
            "{:?}",
            out.report
        );
        assert!(
            out.report
                .iter()
                .any(|l| l.contains(&format!("printed in {n} pieces")))
        );
        assert!(
            out.assembly
                .iter()
                .any(|l| l.contains("first join the pieces"))
        );
        assert!(parse(&args(&["--printed-frame", "--ring-frame"])).is_err());
        assert!(parse(&args(&["--printed-frame", "--combs"])).is_ok());
    }

    /// A folder of presets in Bambu Studio's layout, for the X2D, its
    /// standard print profile and the built-in filaments (small stand-ins,
    /// not Bambu's own).
    #[expect(clippy::disallowed_methods, reason = "writes a test preset folder")]
    fn bambu_profiles(name: &str) -> std::path::PathBuf {
        use ll_print::printer::{FILAMENTS, X2D};
        let d = std::env::temp_dir().join(format!("ll-cli-bambu-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let put = |rel: &str, text: &str| {
            let p = d.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        put("BBL.json", r#"{"version":"test"}"#);
        put(
            &format!("BBL/machine/{}.json", X2D.preset),
            r#"{"printable_height":"261","printer_extruder_variant":["Direct Drive Standard","Bowden Standard"],"nozzle_diameter":["0.4","0.4"]}"#,
        );
        put(
            &format!("BBL/process/{}.json", X2D.process),
            r#"{"layer_height":"0.2"}"#,
        );
        for f in FILAMENTS {
            put(
                &format!("BBL/filament/{}.json", f.preset(&X2D)),
                r#"{"filament_id":"GFA00","nozzle_temperature":["220"]}"#,
            );
        }
        put(
            "BBL/filament/Bambu PLA Matte @BBL X2D 0.4 nozzle.json",
            r#"{"filament_id":"GFA01","nozzle_temperature":["220"]}"#,
        );
        put(
            "BBL/filament/filaments_color_codes.json",
            r##"{"data":[{"fila_color_code":"11102","fila_id":"GFA01","fila_type":"PLA Matte","fila_color_name":{"en":"Ash Gray"},"fila_color":["#9B9EA0FF"]}]}"##,
        );
        d
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "removes its test preset folder")]
    fn a_catalogue_filament_prints_the_structural_parts() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let dir = bambu_profiles("pick");
        let (o, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "150",
            "--printed-frame",
            "--combs",
            "--print-filament",
            "pla matte ash gray",
            "--bambu-project",
            "--bambu-profiles",
            dir.to_str().unwrap(),
        ]))
        .unwrap();
        let out = run(&o).unwrap();
        // The combs and the frame in it, the BOM and the steps.
        assert!(
            out.report
                .iter()
                .any(|l| l.starts_with("info: combs:") && l.contains("of Bambu PLA Matte Ash Gray")),
            "{:?}",
            out.report
        );
        assert!(
            out.report
                .iter()
                .any(|l| l.contains("filament 1 \"Bambu PLA Matte @BBL X2D 0.4 nozzle\"")),
            "{:?}",
            out.report
        );
        let bom = out.assembly.join("\n");
        assert!(bom.contains("edge comb, Bambu PLA Matte Ash Gray"), "{bom}");
        assert!(
            bom.contains("1.75 mm filament, Bambu PLA Matte Ash Gray"),
            "{bom}"
        );
        assert!(!bom.contains("PLA Basic Black"), "{bom}");
        assert!(
            out.assembly
                .iter()
                .any(|l| l.contains("flat in Bambu PLA Matte Ash Gray")),
            "{:?}",
            out.assembly
        );
        // The project's filament is the colour picked.
        let combs = &out.prints.iter().find(|p| p.0 == "combs.3mf").unwrap().1;
        let mut a = zip::ZipArchive::new(std::io::Cursor::new(combs.as_slice())).unwrap();
        let mut s = String::new();
        std::io::Read::read_to_string(
            &mut a.by_name("Metadata/project_settings.config").unwrap(),
            &mut s,
        )
        .unwrap();
        assert!(s.contains("\"#9B9EA0\""), "{s}");
        // A name that's neither built in nor in the catalogue.
        let (bad, _) = parse(&args(&[
            "--combs",
            "--print-filament",
            "PLA Basic Plaid",
            "--bambu-profiles",
            dir.to_str().unwrap(),
        ]))
        .unwrap();
        assert!(
            run(&bad)
                .err()
                .unwrap_or_default()
                .contains("no filament \"PLA Basic Plaid\"")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    #[expect(
        clippy::disallowed_methods,
        reason = "writes and removes its stand-in slicer"
    )]
    fn slice_reports_bambu_studios_times_and_filament() {
        use std::io::Write;
        use std::os::unix::fs::PermissionsExt;
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let dir = bambu_profiles("slice");
        // A stand-in for Bambu Studio: copies a sliced project to the
        // --export-3mf path, after checking it was given a project.
        let sliced = dir.join("sliced.3mf");
        {
            let mut bytes = Vec::new();
            let mut w = zip::ZipWriter::new(std::io::Cursor::new(&mut bytes));
            w.start_file(
                ll_io::slicer::SLICE_INFO,
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            w.write_all(
                br##"<config><plate><metadata key="index" value="1"/>
                  <metadata key="prediction" value="5025"/>
                  <metadata key="weight" value="40.11"/>
                  <filament id="1" type="PLA" color="#000000" used_m="13.07" used_g="40.11"/>
                  </plate></config>"##,
            )
            .unwrap();
            w.finish().unwrap();
            std::fs::write(&sliced, bytes).unwrap();
        }
        let exe = dir.join("bambu-studio");
        std::fs::write(
            &exe,
            format!(
                "#!/bin/sh\n[ \"$1 $2 $5\" = \"--slice 0 --export-3mf\" ] && [ -s \"$7\" ] || exit 3\ncp '{}' \"$6\"\n",
                sliced.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let common = [
            "--layers",
            "3",
            "--diameter",
            "150",
            "--printed-frame",
            "--bambu-project",
            "--bambu-profiles",
            dir.to_str().unwrap(),
        ];
        let mut a = common.to_vec();
        a.extend(["--slice", exe.to_str().unwrap()]);
        let (o, _) = parse(&args(&a)).unwrap();
        let out = run(&o).unwrap();
        let reported = out
            .report
            .iter()
            .filter(|l| {
                l.ends_with(
                    ": Bambu Studio's slice, plate 1: 1 h 24 min, 40.1 g (PLA #000000 13.07 m 40.1 g).",
                )
            })
            .count();
        let projects = out.prints.iter().filter(|p| p.0.ends_with(".3mf")).count();
        assert!(projects > 0);
        assert_eq!(reported, projects, "{:?}", out.report);
        // Our estimate is set beside Bambu Studio's for each project.
        let compared = out
            .report
            .iter()
            .filter(|l| l.contains("our estimate was") && l.contains("from Bambu Studio's"))
            .count();
        assert_eq!(compared, projects, "{:?}", out.report);
        // A slicer that fails is reported, not ignored.
        std::fs::write(&exe, "#!/bin/sh\necho 'no printer preset' >&2\nexit 2\n").unwrap();
        let err = run(&o).err().unwrap();
        assert!(
            err.contains("didn't slice") && err.contains("no printer preset"),
            "{err}"
        );
        // --slice needs the projects.
        let mut b = common[..5].to_vec();
        b.push("--slice");
        assert!(parse(&args(&b)).unwrap_err().contains("--bambu-project"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "writes and removes a test photo")]
    fn depth_planes_put_the_near_half_of_a_photo_on_the_front_layer() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        // A photo: bright on the left, dark on the right.
        let dir = std::env::temp_dir().join(format!("ll-cli-depth-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let photo = dir.join("photo.png");
        {
            let mut bytes = Vec::new();
            let mut enc = png::Encoder::new(&mut bytes, 64, 64);
            enc.set_color(png::ColorType::Grayscale);
            let px: Vec<u8> = (0..64 * 64)
                .map(|k| if k % 64 < 32 { 230 } else { 40 })
                .collect();
            enc.write_header().unwrap().write_image_data(&px).unwrap();
            std::fs::write(&photo, bytes).unwrap();
        }
        let common = [
            "--layers",
            "3",
            "--diameter",
            "150",
            "--photo",
            photo.to_str().unwrap(),
        ];
        // --depth-planes needs a photo, and says when its model isn't there.
        let err = parse(&args(&["--layers", "3", "--depth-planes"]))
            .err()
            .unwrap();
        assert!(err.contains("--photo"), "{err}");
        let mut a = common.to_vec();
        a.extend(["--depth-planes", "/no/such/model.pth"]);
        let err = parse(&args(&a)).err().unwrap();
        assert!(err.contains("no such model file"), "{err}");
        // The front layer's wood: by brightness the bright left half; with
        // the right half nearer (a depth map as the model would give),
        // the right half.
        let wood_right = |o: &Options| {
            use ll_core::geom::Point;
            use ll_core::ops::{Bool, boolean, total_area2};
            let p = piece(o);
            let eval = Evaluator::new(256 << 20)
                .evaluate(&p, o.rules.profiles(o.thickness).unwrap(), Lod::Full)
                .unwrap();
            let front = &eval.layers.last().unwrap().written.written().material;
            let right = boolean(
                front,
                &[vec![vec![
                    Point::new(0, -100_000),
                    Point::new(100_000, -100_000),
                    Point::new(100_000, 100_000),
                    Point::new(0, 100_000),
                ]]],
                Bool::Intersect,
            )
            .unwrap();
            (total_area2(&right), total_area2(front))
        };
        let (o, _) = parse(&args(&common)).unwrap();
        let (r, all) = wood_right(&o);
        assert!(
            2 * r < all,
            "by brightness the front keeps the bright left: {r} of {all}"
        );
        let mut o = o;
        o.depth_map = Some(
            ll_gen::topo::Heights::from_levels(2, 2, vec![0.0, 1.0, 0.0, 1.0], 160)
                .unwrap()
                .encode(),
        );
        let (r, all) = wood_right(&o);
        assert!(
            2 * r > all,
            "with depth the front keeps the near right: {r} of {all}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn our_estimate_is_held_to_30_percent_of_bambu_studios() {
        let l = estimate_line("frame.3mf", 5_400.0, 5_000);
        assert_eq!(
            l,
            "info: frame.3mf: our estimate was 1 h 30 min, +8 % from Bambu Studio's (within ±30 %)."
        );
        let l = estimate_line("frame.3mf", 3_000.0, 5_000);
        assert!(
            l.starts_with("warning: frame.3mf: our estimate was 50 min, -40 % "),
            "{l}"
        );
        assert!(estimate_line("x.3mf", 60.0, 0).starts_with("info: "));
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "removes its test preset folder")]
    fn bambu_projects_replace_the_generic_files() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let dir = bambu_profiles("replace");
        let (o, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "150",
            "--printed-frame",
            "--combs",
            "--bambu-project",
            "--bambu-profiles",
            dir.to_str().unwrap(),
        ]))
        .unwrap();
        let out = run(&o).unwrap();
        let threes: Vec<&(String, Vec<u8>)> = out
            .prints
            .iter()
            .filter(|p| p.0.ends_with(".3mf"))
            .collect();
        assert_eq!(threes.len(), 2);
        for (name, bytes) in threes {
            // A project already can't be read back as a generic file.
            assert!(ll_print::bambu::slots(bytes).is_err(), "{name}");
            let mut a = zip::ZipArchive::new(std::io::Cursor::new(bytes.as_slice())).unwrap();
            let mut s = String::new();
            std::io::Read::read_to_string(
                &mut a.by_name("Metadata/project_settings.config").unwrap(),
                &mut s,
            )
            .unwrap();
            assert!(
                s.contains("\"printer_settings_id\": \"Bambu Lab X2D 0.4 nozzle\""),
                "{s}"
            );
            assert!(s.contains("\"Bambu PLA Basic @BBL X2D 0.4 nozzle\""), "{s}");
            assert!(
                out.report.iter().any(|l| l.starts_with(&format!(
                    "info: {name}: a Bambu Studio project for the Bambu Lab X2D 0.4 nozzle with \"0.20mm Standard @BBL X2D\" and filament 1 \"Bambu PLA Basic @BBL X2D 0.4 nozzle\""
                ))),
                "{:?}",
                out.report
            );
        }
        // Without Bambu Studio's presets: refused, saying where it looked.
        let (o, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "150",
            "--combs",
            "--bambu-project",
            "--bambu-profiles",
            "/nonexistent/presets",
        ]))
        .unwrap();
        let e = run(&o).err().unwrap_or_default();
        assert!(e.contains("found none in /nonexistent/presets"), "{e}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn led_rings_deepen_their_gaps_and_join_the_bom() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (o, _) = parse(&args(&[
            "--layers",
            "4",
            "--diameter",
            "200",
            "--combs",
            "--printed-frame",
            "--led-ring",
            "1=ws2812b-60",
            "--led-ring",
            "3=cob-8mm",
            "--accept-notes",
        ]))
        .unwrap();
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().any(|l| l
                == "info: gaps: 12, 6, 10 mm, back to front; LED rings in gaps 1 (ws2812b-60), 3 (cob-8mm)."),
            "{:?}",
            out.report
        );
        // The combs hold each gap: 3 + 4 × 3.15 + 11.85 + 5.85 + 9.85 mm.
        assert!(
            out.report
                .iter()
                .any(|l| l.contains("4 edge combs, 43.15 × 8 mm")),
            "{:?}",
            out.report
        );
        let a = out.assembly.join("\n");
        assert!(
            a.contains("every finger holds its own gap (12, 6, 10 mm, back to front)"),
            "{a}"
        );
        assert!(
            a.contains("LED strip, WS2812B addressable RGB, 60 LEDs/m, 10 mm"),
            "{a}"
        );
        assert!(
            a.contains("LED strip, COB single colour (no dots), 12 V, 8 mm"),
            "{a}"
        );
        assert!(
            a.contains("between layers 1 and 2 (a 12 mm gap for its 10 mm strip)"),
            "{a}"
        );
        assert!(
            a.contains("between layers 3 and 4 (a 10 mm gap for its 8 mm strip)"),
            "{a}"
        );
        // A gap given too shallow for its ring is warned of; all=, every gap.
        let (o, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "150",
            "--layer-gap",
            "1=8",
            "--led-ring",
            "all=ws2812b-60",
            "--accept-notes",
        ]))
        .unwrap();
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().any(|l| l
                .starts_with("warning: LEDs: gap 1 is 8 mm, but a ring of ws2812b-60 needs 12 mm")),
            "{:?}",
            out.report
        );
        assert!(
            out.report
                .iter()
                .any(|l| l.starts_with("info: gaps: 8, 12 mm")),
            "{:?}",
            out.report
        );
        // Past the stack, a glued piece, an unknown strip: refused.
        for bad in [
            &["--layers", "3", "--led-ring", "3=cob-5mm"][..],
            &["--layers", "3", "--assembly", "glued", "--layer-gap", "1=9"][..],
        ] {
            let (o, _) = parse(&args(bad)).unwrap();
            assert!(run(&o).is_err(), "{bad:?}");
        }
        // The clearance is the piece's, and a strip not in the presets goes
        // in by its width; the owner's BTF strip is a preset.
        let (o, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "150",
            "--led-clearance",
            "2",
            "--led-ring",
            "1=btf-ws2812b-eco-60-ip30",
            "--led-ring",
            "2=12.5mm",
            "--accept-notes",
        ]))
        .unwrap();
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().any(|l| l
                == "info: gaps: 14, 16.5 mm, back to front; LED rings in gaps 1 (btf-ws2812b-eco-60-ip30), 2 (12.5 mm strip)."),
            "{:?}",
            out.report
        );
        let a = out.assembly.join("\n");
        assert!(a.contains("LED strip, 12.5 mm wide"), "{a}");
        assert!(a.contains("LED strip, BTF-LIGHTING WS2812B ECO"), "{a}");
        // BTF's 11 W/m over one 471 mm ring is 5.2 W, ~1 A at 5 V: a 2 A
        // supply leaves a fifth over. The custom strip's power isn't known.
        assert!(
            a.contains("5 V power supply for the LEDs, 2 A or more"),
            "{a}"
        );
        assert!(a.contains("up to 5 W (1.0 A) at full white"), "{a}");
        // WLED: the BTF ring on one data line; the custom one set up by hand.
        assert!(
            out.report
                .iter()
                .any(|l| l.starts_with("info: WLED: 1 ring, ")),
            "{:?}",
            out.report
        );
        assert!(
            out.report
                .iter()
                .any(|l| l.starts_with("warning: WLED: Gap 2") && l.contains("by hand")),
            "{:?}",
            out.report
        );
        let names: Vec<&str> = out.prints.iter().map(|p| p.0.as_str()).collect();
        assert!(names.contains(&"wled/presets.json"), "{names:?}");
        assert!(names.contains(&"wled/README.txt"), "{names:?}");
        assert!(parse(&args(&["--led-ring", "1=ws9999"])).is_err());
        assert!(parse(&args(&["--led-ring", "1=60mm"])).is_err());
        assert!(parse(&args(&["--led-clearance", "11"])).is_err());
        assert!(parse(&args(&["--layer-gap", "1=200"])).is_err());
    }

    #[test]
    fn a_light_board_lights_a_backlit_piece_from_behind() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (o, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "200",
            "--backlit",
            "--backlight",
            "btf-ws2812b-eco-60-ip30",
            "--accept-notes",
        ]))
        .unwrap();
        let out = run(&o).unwrap();
        assert!(
            out.report
                .iter()
                .any(|l| l.starts_with("info: light board: ")
                    && l.contains("rows 16.666 mm apart, 25 mm behind the diffuser")),
            "{:?}",
            out.report
        );
        let board = out
            .prints
            .iter()
            .find(|p| p.0 == "light_board.svg")
            .map(|p| String::from_utf8_lossy(&p.1).into_owned())
            .unwrap();
        assert!(
            board.starts_with("<?xml") || board.starts_with("<svg"),
            "{board}"
        );
        let a = out.assembly.join("\n");
        assert!(a.contains("light board (light_board.svg)"), "{a}");
        assert!(a.contains("5 V power supply for the light board"), "{a}");
        assert!(!a.contains("LED panel, strip grid or light box"), "{a}");
        assert!(a.contains("so one data line feeds all"), "{a}");
        // WLED: the board as a 2D matrix with its gaps file.
        let names: Vec<&str> = out.prints.iter().map(|p| p.0.as_str()).collect();
        assert!(names.contains(&"wled/2d-gaps.json"), "{names:?}");
        assert!(
            out.report
                .iter()
                .any(|l| l.starts_with("info: WLED: light board as a ")),
            "{:?}",
            out.report
        );
        // Not without --backlit, and not a strip without LEDs per metre.
        assert!(parse(&args(&["--backlight", "btf-ws2812b-eco-60-ip30"])).is_err());
        assert!(parse(&args(&["--backlit", "--backlight", "nope"])).is_err());
        // The coupon's distance replaces 1.5 × the pitch.
        let (o20, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "200",
            "--backlit",
            "--backlight",
            "btf-ws2812b-eco-60-ip30",
            "--backlight-distance",
            "20",
        ]))
        .unwrap();
        let m = ll_engine::backlight::of(&piece(&o20)).unwrap();
        assert_eq!(m.distance, 20_000);
        assert!(parse(&args(&["--backlight-distance", "20"])).is_err());
        // Pixel baffles: a grid of slats on sheets, in the BOM and steps.
        let (ob, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "200",
            "--backlit",
            "--backlight",
            "btf-ws2812b-eco-60-ip30",
            "--baffles",
            "--accept-notes",
        ]))
        .unwrap();
        let outb = run(&ob).unwrap();
        assert!(outb.prints.iter().any(|f| f.0 == "baffles_1.svg"));
        assert!(
            outb.report
                .iter()
                .any(|l| l.starts_with("info: pixel baffles: ")),
            "{:?}",
            outb.report
        );
        let ab = outb.assembly.join("\n");
        assert!(ab.contains("pixel baffles (baffles_*.svg)"), "{ab}");
        assert!(ab.contains("Stand the horizontal ones"), "{ab}");
        assert!(parse(&args(&["--baffles"])).is_err());
        // The board WLED runs on, by its name.
        assert_eq!(
            parse(&args(&["--wled-board", "ESP32-C3"])).map(|(o, _)| o.wled_board),
            Ok(Some("esp32c3".to_owned()))
        );
        assert!(parse(&args(&["--wled-board", "uno"])).is_err());
    }

    #[test]
    fn a_front_wash_lights_across_the_front_layer_from_under_the_lip() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        // On pads: the frame is the stack and the 12 mm bay deep.
        let (o, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "150",
            "--printed-frame",
            "--frame-back",
            "--front-wash",
            "btf-ws2812b-eco-60-ip30",
            "--accept-notes",
        ]))
        .unwrap();
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().any(|l| l
                == "info: front wash: a 10 mm strip in a 12 mm bay in front of the front layer, under a 3 mm lip, the front layer on 6 pads."),
            "{:?}",
            out.report
        );
        assert!(
            out.report
                .iter()
                .any(|l| l.contains("printed in one piece, 33 mm deep"))
        );
        let a = out.assembly.join("\n");
        assert!(
            a.contains("stick the front wash, BTF-LIGHTING WS2812B ECO"),
            "{a}"
        );
        assert!(
            a.contains("rests on the 6 pads standing 12 mm on the lip"),
            "{a}"
        );
        assert!(a.contains("1 ring of 471.28 mm"), "{a}");
        // With combs: their front fingers are the bay long.
        let (o, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "150",
            "--printed-frame",
            "--combs",
            "--front-wash",
            "12.5mm",
            "--accept-notes",
        ]))
        .unwrap();
        let out = run(&o).unwrap();
        assert!(
            out.report
                .iter()
                .any(|l| l.contains("their front fingers 14.5 mm long")),
            "{:?}",
            out.report
        );
        // 3 + 3 × 3.15 + 2 × 5.85 + 14.5 mm.
        assert!(
            out.report
                .iter()
                .any(|l| l.contains("4 edge combs, 38.65 × 8 mm")),
            "{:?}",
            out.report
        );
        assert!(parse(&args(&["--front-wash", "cob-8mm"])).is_err());
    }

    #[test]
    fn an_edge_lit_back_lights_the_back_panel_from_a_bay() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let run_with = |extra: &[&str]| {
            let mut a = vec![
                "--layers",
                "3",
                "--diameter",
                "150",
                "--printed-frame",
                "--frame-back",
                "--back-wash",
                "btf-ws2812b-eco-60-ip30",
                "--accept-notes",
            ];
            a.extend_from_slice(extra);
            run(&parse(&args(&a)).unwrap().0).unwrap()
        };
        // On the lip: the stack's 21 mm and the 12 mm bay.
        let out = run_with(&[]);
        assert!(
            out.report.iter().any(|l| l
                == "info: edge-lit back: a 10 mm strip in a 12 mm bay behind the back layer, lighting the back panel's whitened face."),
            "{:?}",
            out.report
        );
        assert!(
            out.report
                .iter()
                .any(|l| l.contains("printed in one piece, 33 mm deep"))
        );
        let a = out.assembly.join("\n");
        assert!(a.contains("white paint or primer"), "{a}");
        assert!(a.contains("Stick the back ring"), "{a}");
        // With combs: their back fingers cross the bay, 3 + 12 mm.
        let out = run_with(&["--combs"]);
        assert!(
            out.report
                .iter()
                .any(|l| l.contains("4 edge combs, 36.15 × 8 mm")),
            "{:?}",
            out.report
        );
        assert!(
            out.report
                .iter()
                .any(|l| l.contains("printed in one piece, 36.35 mm deep"))
        );
        assert!(parse(&args(&["--back-wash", "cob-8mm"])).is_err());
    }

    #[test]
    fn combs_lock_into_a_split_printed_frame_without_glue() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (o, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "260",
            "--printed-frame",
            "--combs",
            "--frame-back",
        ]))
        .unwrap();
        let out = run(&o).unwrap();
        let names: Vec<&str> = out.prints.iter().map(|p| p.0.as_str()).collect();
        assert!(names.contains(&"combs.3mf"), "{names:?}");
        assert!(names.iter().any(|n| n.starts_with("frame")), "{names:?}");
        assert!(
            !out.report.iter().any(|l| l.starts_with("warning:")),
            "{:?}",
            out.report
        );
        assert!(
            out.report
                .iter()
                .any(|l| l.contains("standing in notches in the printed frame's walls")),
            "{:?}",
            out.report
        );
        let steps = out.assembly.join("\n");
        assert!(
            steps.contains("Stand the combs on their open ends"),
            "{steps}"
        );
        assert!(
            steps.contains("the combs' length and 0.2 mm to spare"),
            "{steps}"
        );
        assert!(steps.contains("needs no glue anywhere"), "{steps}");
        assert!(
            steps.contains("dry, the back panel's screws hold the pieces together"),
            "{steps}"
        );
        assert!(!steps.contains("a drop of"), "{steps}");
    }

    #[test]
    fn printed_jig_corners_replace_the_corner_locators() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (o, _) = parse(&args(&[
            "--layers",
            "3",
            "--assembly",
            "glued",
            "--fence",
            "--printed-jig",
            "--outline",
            "rect",
            "--width",
            "280",
            "--height",
            "280",
            "--accept-notes",
        ]))
        .unwrap();
        let out = run(&o).unwrap();
        let names: Vec<&str> = out.prints.iter().map(|p| p.0.as_str()).collect();
        assert_eq!(names, ["jig.3mf", "jig.stl"]);
        assert!(
            out.report
                .iter()
                .any(|l| l.starts_with("info: jig corners: 2 printed, 6 mm tall")),
            "{:?}",
            out.report
        );
        assert!(out.assembly.iter().any(|l| l.starts_with("Jig corners:")));
        assert!(parse(&args(&["--printed-jig"])).is_err());
        assert!(
            parse(&args(&["--fence", "--printed-jig"])).is_err(),
            "spaced"
        );
    }

    #[test]
    fn a_printed_keyhole_insert_replaces_the_hanger_plates() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (o, _) = parse(&args(&[
            "--layers",
            "2",
            "--diameter",
            "150",
            "--frame-back",
            "--printed-keyhole",
        ]))
        .unwrap();
        let out = run(&o).unwrap();
        let names: Vec<&str> = out.prints.iter().map(|p| p.0.as_str()).collect();
        assert_eq!(names, ["keyhole.3mf", "keyhole.stl"]);
        assert!(out.prints[0].1.starts_with(b"PK"));
        assert!(
            out.report
                .iter()
                .any(|l| l.starts_with("info: keyhole insert")),
            "{:?}",
            out.report
        );
        assert!(
            out.assembly
                .iter()
                .any(|l| l.contains("printed keyhole insert"))
        );
        assert!(parse(&args(&["--printed-keyhole"])).is_err());
        assert!(parse(&args(&["--ring-frame", "--printed-keyhole"])).is_err());
    }

    #[test]
    fn the_diffuser_thickness_picked_off_the_coupon_is_printed() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (o, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "150",
            "--backlit",
            "--printed-diffuser",
            "--diffuser-thickness",
            "0.6",
        ]))
        .unwrap();
        let out = run(&o).unwrap();
        assert!(
            out.report
                .iter()
                .any(|l| l.starts_with("info: diffuser: printed, 0.6 mm thick")),
            "{:?}",
            out.report
        );
        assert!(parse(&args(&["--backlit", "--diffuser-thickness", "0.6"])).is_err());
        assert!(
            parse(&args(&[
                "--backlit",
                "--printed-diffuser",
                "--diffuser-thickness",
                "3"
            ]))
            .is_err()
        );
        // The comb fit is recorded in the piece, for the BOM and the scene.
        let (c, _) = parse(&args(&["--combs", "--comb-fit", "0.05"])).unwrap();
        assert_eq!(piece(&c).make.comb_fit_um, Some(50));
    }

    #[test]
    fn filament_prices_reach_the_bom() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (o, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "150",
            "--combs",
            "--filament-price",
            "Bambu PLA Basic=25",
        ]))
        .unwrap();
        let out = run(&o).unwrap();
        let bom = out.assembly.join("\n");
        assert!(
            bom.contains("1.75 mm filament, Bambu PLA Basic Black")
                && bom.contains("at 25.00 a kg"),
            "{bom}"
        );
        assert!(parse(&args(&["--combs", "--filament-price", "cheap"])).is_err());
    }

    #[test]
    fn a_printed_frame_takes_a_screwed_back_panel() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (o, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "150",
            "--printed-frame",
            "--frame-back",
            "--printed-keyhole",
            "--insert-hole",
            "4.1",
        ]))
        .unwrap();
        let p = piece(&o);
        assert!(!p.make.frame && p.make.frame_back && p.make.printed_keyhole);
        assert_eq!(p.make.insert_hole_um, Some(4_100));
        let out = run(&o).unwrap();
        let report = out.report.join("\n");
        assert!(
            report.contains("back panel screwed on with 4 M3 screws")
                && report.contains("in 4.1 mm pockets"),
            "{report}"
        );
        let names: Vec<&str> = out.prints.iter().map(|f| f.0.as_str()).collect();
        assert!(
            names.contains(&"keyhole.3mf") && names.contains(&"frame.3mf"),
            "{names:?}"
        );
        let text = out.assembly.join("\n");
        for want in [
            "frame back panel",
            "4 × M3 heat-set insert",
            "4 × M3 × 8 mm screw",
            "press an M3 heat-set insert into each of the 4 pockets",
        ] {
            assert!(text.contains(want), "{want}: {text}");
        }
        assert!(parse(&args(&["--insert-hole", "4.1"])).is_err());
        assert!(
            parse(&args(&[
                "--printed-frame",
                "--frame-back",
                "--insert-hole",
                "5"
            ]))
            .is_err()
        );
        // Too shallow: one layer pair glued is 6 mm; no panel, and it says so.
        let (g, _) = parse(&args(&[
            "--layers",
            "2",
            "--diameter",
            "150",
            "--assembly",
            "glued",
            "--printed-frame",
            "--frame-back",
        ]))
        .unwrap();
        let out = run(&g).unwrap();
        assert!(
            out.report.iter().any(|l| l.contains("no back panel")),
            "{:?}",
            out.report
        );
        assert!(!out.assembly.join("\n").contains("frame back panel"));
        // 290 mm: the panel (307 mm) doesn't fit a 12 in sheet. The rest
        // still exports, and the frame has no pockets.
        let (big, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "290",
            "--printed-frame",
            "--frame-back",
        ]))
        .unwrap();
        let out = run(&big).unwrap();
        assert!(
            out.report
                .iter()
                .any(|l| l.contains("no back panel: the panel")
                    && l.contains("doesn't fit the sheet")),
            "{:?}",
            out.report
        );
        assert!(!out.assembly.join("\n").contains("heat-set"));
    }

    #[test]
    fn the_frame_joint_is_recorded_and_checked() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (o, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "150",
            "--printed-frame",
            "--frame-joint",
            "0.25",
        ]))
        .unwrap();
        assert_eq!(piece(&o).make.frame_joint_um, Some(250));
        assert!(parse(&args(&["--frame-joint", "0.25"])).is_err());
        assert!(parse(&args(&["--printed-frame", "--frame-joint", "0.6"])).is_err());
    }

    #[test]
    fn a_forward_ring_glows_round_the_front_layer_behind_a_printed_band() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (o, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "150",
            "--printed-frame",
            "--front-ring",
            "btf-ws2812b-eco-60-ip30",
            "--accept-notes",
        ]))
        .unwrap();
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().any(|l| l.starts_with(
                "info: forward ring: a 10 mm strip lying flat in a 12 mm channel in the frame's 16 mm walls"
            )),
            "{:?}",
            out.report
        );
        let names: Vec<&str> = out.prints.iter().map(|p| p.0.as_str()).collect();
        for f in [
            "frame.3mf",
            "ring_band.3mf",
            "ring_band.stl",
            "wled/presets.json",
        ] {
            assert!(names.contains(&f), "{f}: {names:?}");
        }
        let presets = String::from_utf8_lossy(
            &out.prints
                .iter()
                .find(|p| p.0 == "wled/presets.json")
                .unwrap()
                .1,
        )
        .into_owned();
        assert!(presets.contains("\"n\":\"Forward ring\""), "{presets}");
        let a = out.assembly.join("\n");
        assert!(
            a.contains("forward ring's band, Bambu PLA Basic Jade White, 0.8 mm"),
            "{a}"
        );
        assert!(
            a.contains("one per gap (or front wash or forward ring)"),
            "{a}"
        );
        assert!(
            a.contains("lay the forward ring, BTF-LIGHTING WS2812B ECO"),
            "{a}"
        );
        assert!(a.contains("Press the band into the shallow rabbet"), "{a}");
        // Not with a front wash, and not without a printed frame.
        assert!(
            parse(&args(&[
                "--printed-frame",
                "--front-ring",
                "10mm",
                "--front-wash",
                "10mm"
            ]))
            .is_err()
        );
        assert!(parse(&args(&["--front-ring", "10mm"])).is_err());
        assert!(parse(&args(&["--printed-frame", "--front-ring", "cob-9mm"])).is_err());
        // Ring grooves need rings in a printed frame.
        assert!(parse(&args(&["--ring-grooves"])).is_err());
        assert!(parse(&args(&["--printed-frame", "--ring-grooves"])).is_err());
        let (og, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "150",
            "--printed-frame",
            "--led-ring",
            "1=btf-ws2812b-eco-60-ip30",
            "--ring-grooves",
            "--accept-notes",
        ]))
        .unwrap();
        let outg = run(&og).unwrap();
        assert!(
            outg.assembly.join("\n").contains("pressed into its groove"),
            "{:?}",
            outg.assembly
        );
        // The coupon's distance: the channel deepens with it.
        let (o15, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "150",
            "--printed-frame",
            "--front-ring",
            "btf-ws2812b-eco-60-ip30",
            "--ring-standoff",
            "15",
            "--accept-notes",
        ]))
        .unwrap();
        let p15 = piece(&o15);
        assert_eq!(p15.make.ring_standoff_um, Some(15_000));
        let st = ll_engine::front_ring::strip(&p15).unwrap();
        assert_eq!(
            ll_engine::front_ring::floor(&p15, &st),
            800 + 15_000 + st.height
        );
        assert!(parse(&args(&["--ring-standoff", "15"])).is_err());
        assert!(
            parse(&args(&[
                "--printed-frame",
                "--front-ring",
                "10mm",
                "--ring-standoff",
                "40"
            ]))
            .is_err()
        );
    }

    #[test]
    fn a_landscape_scene_cuts_clean() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (o, _) = parse(&args(&[
            "--style",
            "landscape",
            "--faceted",
            "--layers",
            "4",
            "--outline",
            "rect",
            "--width",
            "240",
            "--height",
            "180",
            "--seed",
            "3",
        ]))
        .unwrap();
        assert!(o.landscape && o.faceted && o.seed == 3 && o.layers == 4);
        // Stained atmospherically by default; `--finish none` for no plan.
        assert_eq!(o.finish.as_deref(), Some("ombre"));
        let (plain, _) = parse(&args(&["--style", "landscape", "--finish", "none"])).unwrap();
        assert_eq!(plain.finish.as_deref(), Some("none"));
        assert_eq!(
            ll_export::assembly::finish_plan("none", 4),
            Some(Vec::new())
        );
        let p = piece(&o);
        assert_eq!(p.outline.size(), (240_000, 180_000));
        assert_eq!(p.layers[0].bands[0].family, "landscape");
        let out = run(&o).unwrap();
        assert!(!out.sheets.is_empty());
        assert!(
            out.report
                .iter()
                .all(|l| !l.starts_with("error") && !l.starts_with("warning")),
            "{:?}",
            out.report
        );
        assert!(parse(&args(&["--seed", "4"])).is_err());
        assert!(parse(&args(&["--faceted"])).is_err());
    }

    #[test]
    fn a_landscapes_sky_is_the_one_asked_for() {
        use ll_gen::recipe::Sky;
        use ll_model::project::ParamKey;
        let scene = |more: &[&str]| {
            let all = ["--style", "landscape", "--layers", "6"].iter().chain(more);
            parse(&all.map(|s| (*s).to_owned()).collect::<Vec<_>>())
        };
        let of = |more: &[&str]| scene(more).unwrap().0.sky;
        assert_eq!(of(&[]), None);
        for sky in Sky::ALL {
            assert_eq!(of(&["--sky", sky.name()]), Some(sky));
        }
        assert_eq!(of(&["--no-sun"]), Some(Sky::Empty));
        assert!(scene(&["--sky", "green"]).is_err() && scene(&["--sky"]).is_err());
        let lace = ["--sky", "moon"].map(str::to_owned);
        assert!(parse(&lace).is_err());
        // The settings of the back layer, and how many there are of wood.
        let made = |more: &[&str]| {
            let p = piece(&scene(more).unwrap().0);
            let has = |k: &str| {
                let back = &p.layers[0].bands[0].params;
                back.contains_key(&ParamKey(k.to_owned()))
            };
            let sky = (has("ring"), has("sun"), has("stars"));
            (sky, p.layers.len(), p.make.backlit)
        };
        assert_eq!(made(&[]), ((true, true, false), 6, false));
        assert_eq!(made(&["--sky", "sun"]), ((false, true, false), 6, false));
        assert_eq!(made(&["--sky", "moon"]), ((false, true, true), 6, false));
        assert_eq!(made(&["--no-sun"]), ((false, false, false), 6, false));
        // Lit from behind, a ridge makes room for the diffuser.
        assert_eq!(made(&["--backlit"]), ((true, true, false), 5, true));
        let night = made(&["--backlit", "--sky", "moon"]);
        assert_eq!(night, ((false, true, true), 5, true));
        // An empty sky is the diffuser.
        let empty = made(&["--backlit", "--sky", "empty"]);
        assert_eq!(empty, ((false, false, false), 5, true));
    }

    #[test]
    fn a_street_map_from_osm_cuts_clean_and_credits_osm() {
        // A grid of streets 100 m apart round (51.5, 0), a main road
        // across, a motorway slanting through, a footway (left out).
        let (lat0, lon0) = (51.5_f64, 0.0_f64);
        let dlat = 100.0 / 110_574.0;
        let dlon = 100.0 / (111_320.0 * libm::cos(lat0.to_radians()));
        let mut xml = String::from(
            "<?xml version=\"1.0\"?>\n<osm version=\"0.6\">\n<bounds minlat=\"51.4946\" minlon=\"-0.0087\" maxlat=\"51.5054\" maxlon=\"0.0087\"/>\n",
        );
        let mut id = 0_u32;
        let mut node = |xml: &mut String, lat: f64, lon: f64| -> u32 {
            id += 1;
            xml.push_str(&format!(
                "<node id=\"{id}\" lat=\"{lat:.7}\" lon=\"{lon:.7}\"/>\n"
            ));
            id
        };
        let mut ways = Vec::new();
        for i in -8..=8 {
            let f = f64::from(i);
            let (a, b) = (
                node(&mut xml, lat0 + f * dlat, lon0 - 9.0 * dlon),
                node(&mut xml, lat0 + f * dlat, lon0 + 9.0 * dlon),
            );
            ways.push((a, b, "residential"));
            let (a, b) = (
                node(&mut xml, lat0 - 9.0 * dlat, lon0 + f * dlon),
                node(&mut xml, lat0 + 9.0 * dlat, lon0 + f * dlon),
            );
            ways.push((a, b, "residential"));
        }
        let (a, b) = (
            node(&mut xml, lat0 + 0.5 * dlat, lon0 - 9.0 * dlon),
            node(&mut xml, lat0 + 0.5 * dlat, lon0 + 9.0 * dlon),
        );
        ways.push((a, b, "primary"));
        let (a, b) = (
            node(&mut xml, lat0 - 9.0 * dlat, lon0 - 7.0 * dlon),
            node(&mut xml, lat0 + 9.0 * dlat, lon0 + 6.0 * dlon),
        );
        ways.push((a, b, "motorway"));
        ways.push((1, 2, "footway"));
        for (k, (a, b, h)) in ways.iter().enumerate() {
            xml.push_str(&format!("<way id=\"{}\"><nd ref=\"{a}\"/><nd ref=\"{b}\"/><tag k=\"highway\" v=\"{h}\"/><tag k=\"name\" v=\"{h} {k}\"/></way>\n", 1_000 + k));
        }
        // A river winding right across, between the streets.
        let river: Vec<u32> = (0..19)
            .map(|k| {
                let x = f64::from(k) - 9.0;
                node(
                    &mut xml,
                    lat0 + (-2.5 + 0.8 * libm::sin(x / 2.0)) * dlat,
                    lon0 + x * dlon,
                )
            })
            .collect();
        xml.push_str("<way id=\"2000\">");
        for r in &river {
            xml.push_str(&format!("<nd ref=\"{r}\"/>"));
        }
        xml.push_str("<tag k=\"waterway\" v=\"river\"/></way>\n");
        // The coast, the sea on its right in the south, and a round lake.
        let mut way = |xml: &mut String, id: u32, places: &[(f64, f64)], (k, v): (&str, &str)| {
            let on = places
                .iter()
                .map(|&(x, y)| (lat0 + y * dlat, lon0 + x * dlon));
            let ids: Vec<u32> = on.map(|(lat, lon)| node(xml, lat, lon)).collect();
            let closed = v == "water";
            let refs = ids.iter().chain(ids.first().filter(|_| closed));
            let refs: String = refs.map(|r| format!("<nd ref=\"{r}\"/>")).collect();
            xml.push_str(&format!(
                "<way id=\"{id}\">{refs}<tag k=\"{k}\" v=\"{v}\"/></way>\n"
            ));
        };
        let coast = [(-9.0, -4.4), (-2.0, -4.6), (4.0, -4.3), (9.0, -4.5)];
        way(&mut xml, 2_001, &coast, ("natural", "coastline"));
        let lake = (0..24).map(|k| {
            let a = core::f64::consts::TAU * f64::from(k) / 24.0;
            (2.0 + 1.2 * libm::cos(a), 2.5 + 1.2 * libm::sin(a))
        });
        way(
            &mut xml,
            2_002,
            &lake.collect::<Vec<_>>(),
            ("natural", "water"),
        );
        xml.push_str("</osm>\n");
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/ll-test-town.osm").to_owned();
        crate::out::write_file(&path, &xml).unwrap();
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (o, _) = parse(&args(&[
            "--osm",
            &path,
            "--osm-radius",
            "600",
            "--diameter",
            "200",
            "--layers",
            "3",
        ]))
        .unwrap();
        let p = piece(&o);
        assert_eq!(p.layers.len(), 3);
        assert_eq!(p.outline.size(), (200_000, 200_000));
        let out = run(&o).unwrap();
        assert!(!out.sheets.is_empty());
        assert!(
            out.report
                .iter()
                .all(|l| !l.starts_with("error") && !l.starts_with("warning")),
            "{:?}",
            out.report
        );
        assert!(
            out.report
                .iter()
                .any(|l| l.contains("© OpenStreetMap contributors")),
            "{:?}",
            out.report
        );
        assert!(
            out.report
                .iter()
                .any(|l| l.contains("3 stretches of water cut through the back plate")),
            "{:?}",
            out.report
        );
        // Bars among the roads as well, if asked for.
        let bridge = |with: &[&str]| {
            let asked = [&["--osm", &path, "--osm-radius", "600"][..], with].concat();
            parse(&args(&asked)).unwrap().0.import_opts.bridge
        };
        assert_eq!(bridge(&[]), ll_engine::byo::Bridge::Back);
        assert_eq!(bridge(&["--bridge"]), ll_engine::byo::Bridge::All);
        // A title scored on the frame and the names along the roads still
        // export cleanly.
        let (titled, _) = parse(&args(&[
            "--osm",
            &path,
            "--osm-radius",
            "600",
            "--diameter",
            "200",
            "--layers",
            "3",
            "--osm-title",
            "Testville",
            "--osm-names",
            "all",
        ]))
        .unwrap();
        let named = piece(&titled).layers;
        let named = named.iter().map(|l| ll_model::imported::named(&l.bands[0]));
        assert_eq!(named.collect::<Vec<_>>(), [None, Some(true), Some(true)]);
        let out = run(&titled).unwrap();
        let clean = |l: &String| !l.starts_with("error") && !l.starts_with("warning");
        assert!(out.report.iter().all(clean), "{:?}", out.report);
        let told = out.report.iter().any(|l| l.contains(" roads named"));
        assert!(told, "{:?}", out.report);
        // Bad flags: a radius without a map, a centre out of range.
        assert!(parse(&args(&["--osm-title", "X"])).is_err());
        assert!(parse(&args(&["--osm-names", "all"])).is_err());
        assert!(parse(&args(&["--osm", &path, "--osm-names", "some"])).is_err());
        assert!(parse(&args(&["--osm", &path, "--replace-frame"])).is_err());
        assert!(parse(&args(&["--osm-radius", "500"])).is_err());
        assert!(parse(&args(&["--osm", &path, "--osm-centre", "95,0"])).is_err());
    }

    #[test]
    fn imported_layers_are_cut_as_drawn() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../target/ll-test-import.svg"
        )
        .to_owned();
        crate::out::write_file(
            &path,
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" width="150mm" height="150mm" viewBox="0 0 150 150">
              <g inkscape:groupmode="layer" inkscape:label="Back"><rect x="5" y="5" width="140" height="140"/><rect x="55" y="55" width="40" height="40"/></g>
              <g inkscape:groupmode="layer" inkscape:label="Front"><rect x="5" y="5" width="140" height="140"/><rect x="35" y="35" width="80" height="80"/></g>
            </svg>"#,
        )
        .unwrap();
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (o, _) = parse(&args(&["--import", &path, "--accept-notes"])).unwrap();
        let p = piece(&o);
        assert_eq!(p.layers.len(), 2);
        assert_eq!(p.outline.size(), (140_000, 140_000));
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().any(|l| l
                .starts_with("info: import: 2 layers, back to front: Back, Front; 140 × 140 mm")),
            "{:?}",
            out.report
        );
        assert!(!out.sheets.is_empty(), "{:?}", out.report);
        // No outline of its own with an import; and 72 per inch is offered.
        assert!(parse(&args(&["--import", &path, "--outline-svg", &path])).is_err());
        assert!(parse(&args(&["--import", &path, "--import-dpi", "72"])).is_ok());
        assert!(parse(&args(&["--replace-frame"])).is_err());
        let (o, _) = parse(&args(&["--import", &path, "--replace-frame"])).unwrap();
        assert_eq!(o.import_opts.frame, ll_engine::byo::Frame::Border);
        assert!(parse(&args(&["--bridge"])).is_err());
        // Switches don't take the next argument.
        let (o, _) = parse(&args(&[
            "--import",
            &path,
            "--replace-frame",
            "--bridge",
            "--layers",
            "3",
        ]))
        .unwrap();
        assert_eq!(o.import_opts.bridge, ll_engine::byo::Bridge::All);
        assert_eq!(o.layers, 3);
        let ll_model::project::Outline::Silhouette { frame, .. } = piece(&o).outline else {
            panic!("an import is a silhouette");
        };
        assert_eq!(frame.get(), 18_000);
        assert!(parse(&args(&["--import", &path, "--import-dpi", "300"])).is_err());
        // Made to a size; true size otherwise.
        let (o, _) = parse(&args(&["--import", &path, "--size", "210"])).unwrap();
        assert_eq!(piece(&o).outline.size(), (210_000, 210_000));
        assert!(parse(&args(&["--import", &path, "--size", "5"])).is_err());
        assert!(parse(&args(&["--import-dpi", "72"])).is_err());
    }

    /// An Illustrator file has 72 px to the inch without being told of, and a
    /// layer that's hidden in it isn't cut.
    #[test]
    fn a_drawing_says_itself_who_wrote_it_and_whats_hidden() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../target/ll-test-import-ai.svg"
        )
        .to_owned();
        crate::out::write_file(
            &path,
            r#"<!-- Generator: Adobe Illustrator 28.6.0, SVG Export Plug-In . SVG Version: 1.2.0 Build 709)  -->
            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 612 792"><g>
              <g id="Guides" display="none"><rect width="612" height="792"/></g>
              <g id="The_back"><rect x="6" y="6" width="360" height="360" rx="20"/></g>
              <g id="Front"><rect x="6" y="6" width="360" height="360" rx="20"/><circle cx="186" cy="186" r="100"/></g>
            </g></svg>"#,
        )
        .unwrap();
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (o, _) = parse(&args(&["--import", &path])).unwrap();
        // 360 px are 5 in.
        assert_eq!(piece(&o).outline.size(), (127_000, 127_000));
        let (layers, notes) = o.import.unwrap();
        let names: Vec<&str> = layers.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["The back", "Front"]);
        let said = |w: &str| notes.iter().any(|n| n.contains(w));
        assert!(said("Guides is hidden in the drawing") && said("72 to the inch, as Illustrator"));
        let (o, _) = parse(&args(&["--import", &path, "--import-dpi", "96"])).unwrap();
        assert_eq!(piece(&o).outline.size(), (95_250, 95_250));
    }

    #[test]
    fn a_frame_chamfer_bevels_the_printed_frames_front_edge() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        // The frame's STL: its x extent overall and on the bed (z 0).
        let build = |extra: &[&str]| {
            let mut a = vec!["--layers", "3", "--diameter", "150", "--printed-frame"];
            a.extend_from_slice(extra);
            let (o, _) = parse(&args(&a)).unwrap();
            let p = piece(&o);
            let out = run(&o).unwrap();
            let stl = &out.prints.iter().find(|f| f.0 == "frame.stl").unwrap().1;
            let n = u32::from_le_bytes([stl[80], stl[81], stl[82], stl[83]]) as usize;
            let f =
                |at: usize| f32::from_le_bytes([stl[at], stl[at + 1], stl[at + 2], stl[at + 3]]);
            let (mut lo, mut hi, mut blo, mut bhi) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
            for t in 0..n {
                for v in 0..3 {
                    let at = 84 + t * 50 + 12 + v * 12;
                    let (x, z) = (f(at), f(at + 8));
                    (lo, hi) = (lo.min(x), hi.max(x));
                    if z.abs() < 1e-3 {
                        (blo, bhi) = (blo.min(x), bhi.max(x));
                    }
                }
            }
            (p, hi - lo, bhi - blo)
        };
        let (p0, w0, b0) = build(&[]);
        let (p1, w1, b1) = build(&["--frame-chamfer", "1"]);
        assert_eq!(p0.make.frame_chamfer_um, None);
        assert_eq!(p1.make.frame_chamfer_um, Some(1_000));
        // Square: the bed face is the frame's full width less the
        // first-layer relief. Chamfered: the same width, its first layer
        // 0.9 mm in each side (the 45° face at the layer's middle height).
        let relief = f32::from(u16::try_from(ll_print::comb::RELIEF.1).unwrap()) / 1_000.0;
        assert!((w0 - b0 - 2.0 * relief).abs() < 0.05, "{w0} {b0}");
        assert!((w1 - w0).abs() < 0.05, "{w0} {w1}");
        assert!((w1 - b1 - 1.8).abs() < 0.1, "{w1} {b1}");
        assert!(parse(&args(&["--frame-chamfer", "1"])).is_err());
        assert!(parse(&args(&["--printed-frame", "--frame-chamfer", "5"])).is_err());
    }

    #[test]
    fn a_wider_frame_wall_widens_the_printed_frame_and_its_back_panel() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let build = |extra: &[&str]| {
            let mut a = vec![
                "--layers",
                "3",
                "--diameter",
                "150",
                "--printed-frame",
                "--frame-back",
            ];
            a.extend_from_slice(extra);
            let (o, _) = parse(&args(&a)).unwrap();
            let p = piece(&o);
            let out = run(&o).unwrap();
            // The frame's STL: its x extent.
            let stl = &out.prints.iter().find(|f| f.0 == "frame.stl").unwrap().1;
            let n = u32::from_le_bytes([stl[80], stl[81], stl[82], stl[83]]) as usize;
            let mut lo = f32::MAX;
            let mut hi = f32::MIN;
            for t in 0..n {
                for v in 0..3 {
                    let at = 84 + t * 50 + 12 + v * 12;
                    let x = f32::from_le_bytes([stl[at], stl[at + 1], stl[at + 2], stl[at + 3]]);
                    lo = lo.min(x);
                    hi = hi.max(x);
                }
            }
            (p, hi - lo)
        };
        let (p8, w8) = build(&[]);
        let (p14, w14) = build(&["--frame-wall", "14"]);
        assert_eq!(p8.make.frame_wall_um, None);
        assert_eq!(p14.make.frame_wall_um, Some(14_000));
        // 6 mm more wall each side.
        assert!((w14 - w8 - 12.0).abs() < 0.2, "{w8} {w14}");
        assert!(parse(&args(&["--frame-wall", "14"])).is_err());
        assert!(parse(&args(&["--printed-frame", "--frame-wall", "30"])).is_err());
    }

    #[test]
    fn crush_ribs_widen_the_comb_slots_and_are_recorded() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (o, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "150",
            "--combs",
            "--crush-ribs",
        ]))
        .unwrap();
        assert!(piece(&o).make.comb_ribs);
        let out = run(&o).unwrap();
        // 3 mm sheets + 0.15 mm fit + 0.3 mm for the ribs.
        assert!(
            out.report
                .iter()
                .any(|l| l.contains("slots 3.45, 3.45, 3.45") && l.contains("crush rib")),
            "{:?}",
            out.report
        );
        assert!(
            out.assembly
                .iter()
                .any(|l| l.contains("crush rib on each wall"))
        );
        assert!(parse(&args(&["--crush-ribs"])).is_err());
    }

    #[test]
    fn combs_print_for_a_spaced_mandala_in_place_of_spacers() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (o, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "150",
            "--combs",
            "--layer-thickness",
            "front=2.9",
        ]))
        .unwrap();
        assert_eq!(o.layer_thickness, [(0, 2_900)]);
        let out = run(&o).unwrap();
        let names: Vec<&str> = out.prints.iter().map(|p| p.0.as_str()).collect();
        assert_eq!(names, ["combs.3mf", "comb.stl"]);
        assert!(out.prints[0].1.starts_with(b"PK"));
        // The front's slot fits its thinner sheet; no rim was refused.
        assert!(
            out.report
                .iter()
                .any(|l| l.contains("slots 3.15, 3.15, 3.05")),
            "{:?}",
            out.report
        );
        assert!(!out.report.iter().any(|l| l.starts_with("warning: combs")));
        assert!(out.assembly.iter().any(|l| l.starts_with("Combs: print 4")));
        assert!(out.sheets.iter().all(|s| !s.contents.contains("spacer")));
        // Only with spaced layers, not with the ring frame, and slots only
        // with combs.
        assert!(parse(&args(&["--combs", "--assembly", "glued"])).is_err());
        assert!(parse(&args(&["--combs", "--ring-frame"])).is_err());
        assert!(parse(&args(&["--layer-thickness", "2=3.1"])).is_err());
        assert!(parse(&args(&["--comb-fit", "0.1"])).is_err());
        let (fit, _) = parse(&args(&["--combs", "--comb-fit", "-0.05"])).unwrap();
        assert_eq!(fit.comb_fit, -50);
        assert!(parse(&args(&["--combs", "--comb-fit", "2"])).is_err());
        assert!(parse(&args(&["--combs", "--layer-thickness", "0=3.1"])).is_err());
        let far = parse(&args(&[
            "--layers",
            "3",
            "--combs",
            "--layer-thickness",
            "9=3",
        ]))
        .unwrap()
        .0;
        assert!(run(&far).is_err());
    }

    #[test]
    fn a_glued_mandala_has_pins_and_no_spacers() {
        let mut o = Options {
            layers: 4,
            diameter: 180_000,
            glued: true,
            ..Options::default()
        };
        // The mandala layers are designed for spacing: glued, the glue
        // checks flag the lace that sits over the windows behind it.
        o.rules.accept_notes = true;
        let out = run(&o).unwrap();
        assert!(
            out.report
                .iter()
                .all(|l| l.starts_with("info") || l.contains("35 mm from any glue")),
            "{:?}",
            out.report
        );
        assert!(
            out.assembly_html
                .contains("Layer 3: glue here, then layer 4")
        );
        assert!(out.sheets.iter().all(|s| !s.contents.contains("spacers")));
        assert!(out.assembly.iter().any(|l| l.contains("Pins: 2 lengths")));
        assert!(out.assembly_html.contains("Glued mandala"));
        let spaced = run(&Options { glued: false, ..o }).unwrap();
        assert!(spaced.sheets.iter().any(|s| s.contents.contains("spacers")));
    }

    #[test]
    fn an_aligned_glued_mandala_needs_no_glue_notes() {
        let o = Options {
            layers: 5,
            diameter: 200_000,
            aligned: true,
            glued: true,
            ..Options::default()
        };
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().all(|l| l.starts_with("info")),
            "{:?}",
            out.report
        );
        assert_eq!(out.sheets.len(), 5);
        assert!(out.assembly_html.contains("Glued aligned mandala"));
        assert!(!out.assembly.iter().any(|l| l.contains("Fence")));
        let fenced = run(&Options { fence: true, ..o }).unwrap();
        assert_eq!(
            fenced
                .sheets
                .iter()
                .filter(|s| s.contents.contains("fence ring"))
                .count(),
            4,
            "a ring around every layer behind the front"
        );
        assert!(fenced.assembly.iter().any(|l| l.starts_with("Fence:")));
    }

    #[test]
    fn a_rosette_mandala_cuts_clean_with_changing_motifs() {
        let o = Options {
            layers: 5,
            diameter: 220_000,
            rosette: true,
            ..Options::default()
        };
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().all(|l| l.starts_with("info")),
            "{:?}",
            out.report
        );
        assert_eq!(out.sheets.len(), 5);
        let p = piece(&o);
        let motifs: Vec<String> = p.layers[1..]
            .iter()
            .map(|l| {
                match l.bands[0]
                    .params
                    .get(&ll_model::project::ParamKey("motifs".into()))
                {
                    Some(ll_model::project::ParamValue::Text(t)) => t.clone(),
                    _ => String::new(),
                }
            })
            .collect();
        assert!(motifs.windows(2).all(|w| w[0] != w[1]), "{motifs:?}");
    }

    #[test]
    fn hardwood_mandalas_thicken_their_walls_and_cut_clean() {
        let mut o = Options {
            layers: 4,
            diameter: 200_000,
            ..Options::default()
        };
        o.rules.material = "walnut-3mm-20w".to_owned();
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().all(|l| l.starts_with("info")),
            "{:?}",
            out.report
        );
        let p = piece(&o);
        let wall = p.layers[1].bands[0]
            .params
            .get(&ll_model::project::ParamKey("wall".into()))
            .cloned();
        assert_eq!(
            wall,
            Some(ll_model::project::ParamValue::Len(
                ll_model::units::Um::new_checked(3_500).unwrap()
            ))
        );
    }

    #[test]
    fn sheet_and_grain_options() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (o, _) = parse(&args(&["--sheet", "600x140", "--grain", "y"])).unwrap();
        assert_eq!(o.stock, (600_000, 140_000));
        assert!(!o.rules.grain_along_x);
        assert!(parse(&args(&["--sheet", "600"])).is_err());
        assert!(parse(&args(&["--grain", "z"])).is_err());
        // A 120 mm piece on a 140 mm-wide board: one layer per board width,
        // three in a row on a 400 mm board (the A20 Pro's bed).
        let o = Options {
            layers: 3,
            diameter: 120_000,
            stock: (400_000, 140_000),
            ..Options::default()
        };
        let out = run(&o).unwrap();
        assert!(
            out.sheets[0]
                .contents
                .starts_with("L3of3-FRONT, L2of3-MID, L1of3-BACK"),
            "three 120 mm layers in a row on a 400 mm board: {}",
            out.sheets[0].contents
        );
        // Longer than the bed: refused.
        assert!(
            run(&Options {
                stock: (600_000, 140_000),
                ..o
            })
            .is_err()
        );
    }

    const HEART: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="90mm" viewBox="0 0 100 90"><path d="M50 88 C20 65 0 45 0 25 A25 25 0 0 1 50 20 A25 25 0 0 1 100 25 C100 45 80 65 50 88 Z"/></svg>"#;

    #[test]
    fn a_heart_silhouette_cuts_clean_in_every_style() {
        let (pts, w, h) = ll_io::svg_import::silhouette(HEART, 220_000).unwrap();
        for (vortex, islamic, voronoi) in [
            (false, false, false),
            (true, false, false),
            (false, true, false),
            (false, false, true),
        ] {
            let o = Options {
                layers: 4,
                vortex,
                islamic,
                voronoi,
                silhouette: Some((pts.clone(), w, h, 18_000)),
                ..Options::default()
            };
            let out = run(&o).unwrap();
            assert!(
                out.report
                    .iter()
                    .all(|l| !l.starts_with("note") && !l.starts_with("error")),
                "{:?}",
                out.report
            );
            assert!(
                out.assembly_html
                    .contains(&format!("220 × {} mm shape", mm(h)))
            );
            assert_eq!(out.sheets.len(), 4);
        }
    }

    const OWL: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 120">
  <ellipse cx="50" cy="62" rx="45" ry="56"/>
  <circle id="head" cx="50" cy="34" r="24"/>
  <g id="eye"><circle cx="40" cy="31" r="7"/><circle cx="60" cy="31" r="7"/></g>
  <g id="wing"><ellipse cx="18" cy="74" rx="10" ry="26"/><ellipse cx="82" cy="74" rx="10" ry="26"/></g>
</svg>"#;

    #[test]
    fn an_owl_with_tagged_regions_at_their_own_depths() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/ll-test-owl.svg").to_owned();
        crate::out::write_file(&path, OWL).unwrap();
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (o, _) = parse(&args(&[
            "--style",
            "voronoi",
            "--layers",
            "5",
            "--outline-svg",
            &path,
            "--size",
            "240",
            "--region",
            "wing=islamic@3",
            "--region",
            "head=rosette@4",
            "--region",
            "eye=solid@4",
        ]))
        .unwrap();
        assert_eq!(o.regions.len(), 5, "head, 2 eyes, 2 wings");
        let p = piece(&o);
        let fams = |j: usize| -> Vec<String> {
            p.layers[j].bands.iter().map(|b| b.family.clone()).collect()
        };
        // Behind its layer: just the base; on it: its lace; in front: a window.
        assert!(!fams(1).contains(&"islamic".to_owned()));
        assert!(fams(2).contains(&"islamic".to_owned()));
        assert_eq!(fams(3).iter().filter(|f| *f == "window").count(), 1);
        assert!(fams(3).contains(&"rosette".to_owned()) && fams(3).contains(&"solid".to_owned()));
        assert_eq!(fams(4).iter().filter(|f| *f == "window").count(), 3);
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().all(|l| l.starts_with("info")),
            "{:?}",
            out.report
        );
        // An unknown region, or regions without a shape, are refused.
        assert!(
            parse(&args(&[
                "--outline-svg",
                &path,
                "--region",
                "tail=voronoi@2"
            ]))
            .unwrap_err()
            .contains("head, eye, wing")
        );
        assert!(parse(&args(&["--region", "head=voronoi@2"])).is_err());
        assert!(parse(&args(&["--outline-svg", &path, "--region", "head=stars@2"])).is_err());
    }

    #[test]
    fn the_sheet_must_fit_the_machines_bed() {
        let k40 = Options {
            layers: 2,
            diameter: 160_000,
            rules: Rules {
                material: "ply-3mm-k40".to_owned(),
                ..Rules::default()
            },
            ..Options::default()
        };
        let Err(e) = run(&k40) else {
            panic!("a 12 in sheet on a K40")
        };
        assert!(
            e.contains("bigger than the K40") && e.contains("--sheet 300x200"),
            "{e}"
        );
        let out = run(&Options {
            stock: (300_000, 200_000),
            ..k40
        })
        .unwrap();
        assert!(out.report[0].starts_with("warning: the K40 40 W glass CO2 has no air assist"));
        // A Glowforge's cut area fits a 12 in sheet turned: it says so.
        let Err(e) = run(&Options {
            rules: Rules {
                material: "ply-3mm-glowforge".to_owned(),
                ..Rules::default()
            },
            ..Options::default()
        }) else {
            panic!("a 12 in sheet in a Glowforge")
        };
        assert!(e.contains("279 × 495 mm"), "{e}");
        // Every built-in material's machine exists.
        let b = crate::catalog::get().unwrap();
        for m in &b.profiles.materials {
            assert!(b.profiles.machine(&m.machine).is_some(), "{}", m.id);
        }
    }

    #[test]
    fn a_walnut_front_on_ply_layers() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (o, _) = parse(&args(&[
            "--layers",
            "3",
            "--diameter",
            "180",
            "--layer-material",
            "front=walnut-3mm-20w",
        ]))
        .unwrap();
        assert_eq!(o.layer_materials, [(0, "walnut-3mm-20w".to_owned())]);
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().all(|l| l.starts_with("info")),
            "{:?}",
            out.report
        );
        let names: Vec<&str> = out.sheets.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names[0], "01_mandala_L3of3-FRONT_walnut-3mm-20w.svg");
        assert!(out.sheets[0].contents.contains("(in Walnut 3 mm)"));
        // Each sheet is cut, and remembered, as the wood it is.
        let front = &out.sheets[0];
        assert_eq!(front.material, "walnut-3mm-20w");
        assert_eq!((front.cut.speed_um_s, front.cut.passes), (4_000, 2));
        for f in &out.sheets[1..] {
            assert_eq!(f.material, "ply-3mm-20w");
            assert_eq!((f.cut.speed_um_s, f.cut.passes), (8_000, 2));
        }
        let known = |l: &String| l.starts_with("info: Layer 3: Walnut 3 mm (seed values");
        assert!(out.report.iter().any(known), "{:?}", out.report);
        assert!(out.assembly_html.contains("For Walnut 3 mm"));
        // The front is as in a piece all of walnut, the others as in ply.
        let of = |material: &str| {
            let mut one = Options {
                layer_materials: Vec::new(),
                ..o.clone()
            };
            one.rules.material = material.to_owned();
            piece(&one).layers
        };
        let (mixed, ply, walnut) = (piece(&o).layers, of("ply-3mm-20w"), of("walnut-3mm-20w"));
        assert_eq!((&mixed[..2], &mixed[2]), (&ply[..2], &walnut[2]));
        assert_ne!(ply[2], walnut[2]);
        assert!(parse(&args(&["--layer-material", "walnut"])).is_err());
        for (layer, wood) in [(9, "walnut-3mm-20w"), (1, "walnut")] {
            let bad = Options {
                layer_materials: vec![(layer, wood.to_owned())],
                ..o.clone()
            };
            assert!(run(&bad).is_err());
        }
    }

    /// A moiré's gratings only make their bands when they're drawn alike, and
    /// a rose window's tracery only fits its lights.
    #[test]
    fn layers_in_step_are_drawn_for_the_strictest_wood() {
        let plain = Options {
            layers: 3,
            ..Options::default()
        };
        let moire = Options {
            moire: Some(ll_gen::moire::Form::Lines),
            ..plain.clone()
        };
        let tracery = Options {
            tracery: true,
            ..plain.clone()
        };
        let deco = Options {
            deco: true,
            ..plain
        };
        for one in [moire, tracery, deco] {
            let mixed = Options {
                layer_materials: vec![(0, "walnut-3mm-20w".to_owned())],
                ..one.clone()
            };
            let mut walnut = one;
            walnut.rules.material = "walnut-3mm-20w".to_owned();
            assert_eq!(piece(&mixed).layers, piece(&walnut).layers);
        }
    }

    #[test]
    fn a_rectangular_shadow_box_cuts_clean() {
        let o = Options {
            layers: 3,
            rect: Some((180_000, 240_000, 12_000)),
            ..Options::default()
        };
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().all(|l| l.starts_with("info")),
            "{:?}",
            out.report
        );
        assert!(out.assembly_html.contains("180 × 240 mm"));
        for s in &out.sheets {
            assert!(ll_export::svg::lint::lint(&ll_export::svg::write::write(&s.doc)).is_empty());
        }
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (p, _) = parse(&args(&[
            "--outline",
            "rect",
            "--width",
            "200",
            "--height",
            "150",
        ]))
        .unwrap();
        assert_eq!(
            (p.rect, p.diameter),
            (Some((200_000, 150_000, 10_000)), 150_000)
        );
        assert!(parse(&args(&["--outline", "rect", "--width", "100"])).is_err());
        for (v, sw) in [
            ("xcs", ll_model::profiles::LaserSoftware::Xcs),
            ("lasergrbl", ll_model::profiles::LaserSoftware::LaserGrbl),
            ("glowforge", ll_model::profiles::LaserSoftware::Glowforge),
        ] {
            assert_eq!(
                parse(&args(&["--software", v])).unwrap().0.rules.software,
                sw
            );
        }
        assert!(parse(&args(&["--software", "ezcad"])).is_err());
    }

    #[test]
    fn sizes_that_once_left_thin_walls_or_loose_specks_cut_clean() {
        // Regressions: split wedge cells (aligned 195) and specks left
        // inside a hole (lace 255).
        for (aligned, d) in [(true, 195_000), (false, 255_000)] {
            let o = Options {
                layers: 3,
                diameter: d,
                aligned,
                ..Options::default()
            };
            let out = run(&o).unwrap();
            assert!(
                out.report.iter().all(|l| l.starts_with("info")),
                "{d}: {:?}",
                out.report
            );
        }
    }

    #[test]
    fn k40_files_merge_outlines_into_red() {
        let mut o = Options {
            layers: 3,
            diameter: 160_000,
            ..Options::default()
        };
        o.rules.software = ll_model::profiles::LaserSoftware::K40Whisperer;
        let out = run(&o).unwrap();
        for s in &out.sheets {
            let svg = ll_export::svg::write::write(&s.doc);
            assert!(!svg.contains("#00E000"), "no green for K40");
            assert!(ll_export::svg::lint::lint(&svg).is_empty());
        }
        assert!(out.assembly[0].starts_with("K40 Whisperer"));
    }

    #[test]
    fn a_guilloche_mandala_cuts_clean_with_every_curve_band() {
        let o = Options {
            layers: 6,
            diameter: 260_000,
            guilloche: true,
            ..Options::default()
        };
        let p = piece(&o);
        let mut seen = std::collections::BTreeSet::new();
        for l in &p.layers {
            for b in &l.bands {
                if let Some(ll_model::project::ParamValue::Text(m)) = b
                    .params
                    .get(&ll_model::project::ParamKey("motifs".to_owned()))
                {
                    seen.extend(m.split(',').map(str::to_owned));
                }
            }
        }
        for m in ["wave", "lattice", "loops", "braid", "spiral"] {
            assert!(seen.contains(m), "{m} missing: {seen:?}");
        }
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().all(|l| l.starts_with("info")),
            "{:?}",
            out.report
        );
    }

    #[test]
    fn a_bokeh_piece_cuts_clean() {
        let o = Options {
            layers: 3,
            diameter: 240_000,
            bokeh: true,
            ..Options::default()
        };
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().all(|l| l.starts_with("info")),
            "{:?}",
            out.report
        );
    }

    #[test]
    fn a_doyle_mandala_cuts_clean() {
        let o = Options {
            layers: 5,
            diameter: 260_000,
            doyle: true,
            ..Options::default()
        };
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().all(|l| l.starts_with("info")),
            "{:?}",
            out.report
        );
    }

    #[test]
    fn folk_tunnels_cut_clean_and_credit_their_tradition() {
        use ll_model::project::{ParamKey, ParamValue};
        let args = |a: &[&str]| -> Vec<String> { a.iter().map(|s| (*s).to_owned()).collect() };
        for name in ll_gen::folk::NAMES {
            let (o, _) = parse(&args(&[
                "--folk",
                name,
                "--layers",
                "4",
                "--diameter",
                "200",
            ]))
            .unwrap();
            let p = piece(&o);
            assert_eq!(p.layers.len(), 4);
            // As drawn at the back, grown evenly to 3 mm at the front.
            let levels: Vec<_> = p
                .layers
                .iter()
                .map(|l| l.bands[0].params.get(&ParamKey("level".into())).cloned())
                .collect();
            let um = |v: i64| {
                Some(ParamValue::Len(
                    ll_model::units::Um::new_checked(v).unwrap(),
                ))
            };
            assert_eq!(levels, [um(0), um(1_000), um(2_000), um(3_000)]);
            assert!(p.layers.iter().all(|l| {
                l.bands[0].params.get(&ParamKey("folk".into()))
                    == Some(&ParamValue::Text(name.to_owned()))
            }));
            let out = run(&o).unwrap();
            assert!(
                out.report[0].starts_with(&format!("Folk paper-cut `{name}`: after ")),
                "{:?}",
                out.report
            );
            assert!(
                out.report[1..].iter().all(|l| l.starts_with("info")),
                "{name}: {:?}",
                out.report
            );
        }
        assert!(parse(&args(&["--folk", "picado", "--style", "julia"])).is_err());
        assert!(parse(&args(&["--folk", "picado", "--shape", "circle(9)"])).is_err());
        assert!(parse(&args(&["--style", "shape", "--folk", "jianzhi"])).is_ok());
    }

    #[test]
    fn a_julia_tunnel_cuts_clean_down_to_the_set() {
        use ll_model::project::{ParamKey, ParamValue};
        let args = |a: &[&str]| -> Vec<String> { a.iter().map(|s| (*s).to_owned()).collect() };
        let (o, _) = parse(&args(&[
            "--style",
            "julia",
            "--layers",
            "5",
            "--diameter",
            "200",
        ]))
        .unwrap();
        assert_eq!(o.julia.as_deref(), Some("rabbit"));
        let p = piece(&o);
        assert_eq!(p.layers.len(), 5);
        let form = |i: usize| match p.layers[i].bands[0].params.get(&ParamKey("form".into())) {
            Some(ParamValue::Text(t)) => t.clone(),
            _ => String::new(),
        };
        assert_eq!(form(0), "set");
        assert!((1..5).all(|i| form(i) == "window"));
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().all(|l| l.starts_with("info")),
            "{:?}",
            out.report
        );
        let (o, _) = parse(&args(&["--julia", "basilica", "--layers", "4"])).unwrap();
        assert_eq!(o.julia.as_deref(), Some("basilica"));
        assert!(parse(&args(&["--julia", "0.285,0.01"])).is_err());
    }

    #[test]
    fn a_shape_tunnel_cuts_clean() {
        let args = |a: &[&str]| -> Vec<String> { a.iter().map(|s| (*s).to_owned()).collect() };
        for a in [
            &["--style", "shape", "--layers", "4", "--diameter", "200"][..],
            &[
                "--shape",
                "subtract(polygon(8, 60), ring(6, circle(25)))",
                "--layers",
                "3",
                "--diameter",
                "200",
            ],
        ] {
            let (o, _) = parse(&args(a)).unwrap();
            assert!(o.shape.is_some(), "{a:?}");
            let out = run(&o).unwrap();
            assert!(
                out.report.iter().all(|l| l.starts_with("info")),
                "{a:?}: {:?}",
                out.report
            );
        }
        let e = parse(&args(&["--shape", "circle(10"])).unwrap_err();
        assert!(e.contains("--shape"), "{e}");
    }

    #[test]
    fn chladni_and_ripple_stacks_cut_clean() {
        let args = |a: &[&str]| -> Vec<String> { a.iter().map(|s| (*s).to_owned()).collect() };
        for a in [
            &["--style", "chladni", "--layers", "4", "--diameter", "200"][..],
            &["--style", "ripple", "--layers", "3", "--diameter", "200"],
            &["--sources", "3", "--layers", "3", "--diameter", "200"],
        ] {
            let (o, _) = parse(&args(a)).unwrap();
            assert!(o.chladni || o.ripple.is_some(), "{a:?}");
            let out = run(&o).unwrap();
            assert!(
                out.report.iter().all(|l| l.starts_with("info")),
                "{a:?}: {:?}",
                out.report
            );
        }
    }

    #[test]
    fn an_opart_piece_cuts_clean() {
        let o = Options {
            diameter: 260_000,
            opart: true,
            ..Options::default()
        };
        assert_eq!(piece(&o).layers.len(), 2);
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().all(|l| l.starts_with("info")),
            "{:?}",
            out.report
        );
    }

    #[test]
    fn a_fractal_piece_is_finest_in_front() {
        for (kind, deep) in [
            (ll_gen::fractal::Kind::Carpet, 3),
            (ll_gen::fractal::Kind::Triangle, 4),
        ] {
            let o = Options {
                layers: 3,
                diameter: 260_000,
                fractal: Some(kind),
                ..Options::default()
            };
            let p = piece(&o);
            let depths: Vec<i64> = p
                .layers
                .iter()
                .map(|l| {
                    match l.bands[0]
                        .params
                        .get(&ll_model::project::ParamKey("depth".to_owned()))
                    {
                        Some(ll_model::project::ParamValue::Int(d)) => *d,
                        _ => 0,
                    }
                })
                .collect();
            // The back is plain; only its hang hole goes through.
            assert_eq!(p.layers[0].bands[0].family, "solid");
            assert_eq!(depths, vec![0, 1, deep], "back to front");
            let out = run(&o).unwrap();
            assert!(
                out.report.iter().all(|l| l.starts_with("info")),
                "{}: {:?}",
                kind.name(),
                out.report
            );
        }
    }

    #[test]
    fn shaped_outlines_cut_clean() {
        for args in [
            &[
                "--outline",
                "superellipse",
                "--width",
                "200",
                "--height",
                "260",
            ][..],
            &["--outline", "superformula", "--size", "240"][..],
            // Deep lobes: glued, as a spacer can't hide in a narrow lobe.
            &[
                "--outline",
                "superformula",
                "--m",
                "6",
                "--n1",
                "4",
                "--n2",
                "6",
                "--n3",
                "6",
                "--assembly",
                "glued",
            ][..],
            &[
                "--outline",
                "superformula",
                "--m",
                "12",
                "--n1",
                "15",
                "--n2",
                "20",
                "--n3",
                "3",
            ][..],
            &["--outline", "koch", "--depth", "3", "--size", "260"][..],
        ] {
            let mut a: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
            a.extend(["--style", "kumiko", "--layers", "2"].map(str::to_owned));
            let (o, _) = parse(&a).unwrap();
            assert!(o.silhouette.is_some(), "{args:?}");
            let out = run(&o).unwrap();
            assert!(
                out.report.iter().all(|l| l.starts_with("info")),
                "{args:?}: {:?}",
                out.report
            );
        }
        let bad =
            |a: &[&str]| parse(&a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>()).is_err();
        assert!(
            bad(&["--outline", "superformula", "--m", "5.5"]),
            "a fractional m"
        );
        assert!(bad(&["--outline", "superellipse", "--exponent", "1"]));
    }

    #[test]
    fn a_moire_stack_cuts_clean_in_every_form() {
        for (form, layers) in [
            (ll_gen::moire::Form::Lines, 2),
            (ll_gen::moire::Form::Rings, 2),
            (ll_gen::moire::Form::Spokes, 3),
            (ll_gen::moire::Form::Waves, 2),
        ] {
            let o = Options {
                layers,
                diameter: 240_000,
                moire: Some(form),
                ..Options::default()
            };
            let out = run(&o).unwrap();
            assert!(
                out.report.iter().all(|l| l.starts_with("info")),
                "{}: {:?}",
                form.name(),
                out.report
            );
        }
    }

    #[test]
    fn a_filled_rectangle_carries_the_pattern_to_its_frame() {
        let args: Vec<String> = [
            "--style",
            "kumiko",
            "--kumiko",
            "kikko",
            "--layers",
            "2",
            "--outline",
            "rect",
            "--width",
            "200",
            "--height",
            "280",
            "--corner",
            "8",
            "--fill",
            "--assembly",
            "glued",
        ]
        .map(str::to_owned)
        .to_vec();
        let (o, _) = parse(&args).unwrap();
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().all(|l| l.starts_with("info")),
            "{:?}",
            out.report
        );
        // Cells reach the corners: the pattern isn't kept to the 200 mm
        // circle in the middle.
        let p = piece(&o);
        assert!(matches!(p.outline, Outline::RoundedRect { .. }));
        assert_eq!(
            p.outline.frame().map(ll_model::units::Um::get),
            Some(18_000)
        );
        assert!(out.assembly_html.contains("200 × 280 mm"));
        let bad = |change: &[&str]| {
            let more = change.iter().map(|a| (*a).to_owned());
            parse(&args.iter().cloned().chain(more).collect::<Vec<_>>()).is_err()
        };
        assert!(bad(&["--width", "100"]) && bad(&["--frame", "12"]));
        assert!(!bad(&["--frame", "24"]));
        assert!(
            parse(&["--fill".to_owned()]).is_err(),
            "--fill needs a rectangle"
        );
    }

    #[test]
    fn a_kumiko_piece_cuts_clean_spaced_and_glued() {
        for (pattern, glued) in [
            (ll_gen::kumiko::Pattern::Asanoha, true),
            (ll_gen::kumiko::Pattern::Kikko, false),
            (ll_gen::kumiko::Pattern::Shippo, true),
        ] {
            let o = Options {
                layers: 2,
                diameter: 240_000,
                kumiko: Some(pattern),
                glued,
                ..Options::default()
            };
            let out = run(&o).unwrap();
            assert!(
                out.report.iter().all(|l| l.starts_with("info")),
                "{}: {:?}",
                pattern.name(),
                out.report
            );
        }
    }

    #[test]
    fn an_apollonian_mandala_cuts_clean() {
        for layers in [3, 7] {
            let o = Options {
                layers,
                diameter: 260_000,
                apollonian: true,
                ..Options::default()
            };
            let out = run(&o).unwrap();
            assert!(
                out.report.iter().all(|l| l.starts_with("info")),
                "{layers} layers: {:?}",
                out.report
            );
        }
    }

    #[test]
    fn a_sunflower_mandala_cuts_clean() {
        let o = Options {
            layers: 4,
            diameter: 220_000,
            sunflower: true,
            ..Options::default()
        };
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().all(|l| l.starts_with("info")),
            "{:?}",
            out.report
        );
    }

    #[test]
    fn a_voronoi_mandala_cuts_clean() {
        let o = Options {
            layers: 4,
            diameter: 220_000,
            voronoi: true,
            ..Options::default()
        };
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().all(|l| l.starts_with("info")),
            "{:?}",
            out.report
        );
    }

    #[test]
    fn an_islamic_star_mandala_cuts_clean() {
        let o = Options {
            layers: 4,
            diameter: 200_000,
            islamic: true,
            ..Options::default()
        };
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().all(|l| l.starts_with("info")),
            "{:?}",
            out.report
        );
        assert!(out.assembly_html.contains("Islamic star mandala"));
    }

    #[test]
    fn a_three_layer_160mm_mandala_cuts_clean() {
        let o = Options {
            layers: 3,
            diameter: 160_000,
            stock: (304_800, 304_800),
            ..Options::default()
        };
        let out = run(&o).unwrap();
        assert!(
            out.report.iter().all(|l| l.starts_with("info")),
            "{:?}",
            out.report
        );
        assert!(!out.sheets.is_empty());
        assert!(
            out.sheets[0].name.contains("FRONT"),
            "{}",
            out.sheets[0].name
        );
        for s in &out.sheets {
            assert!(lint(&write(&s.doc)).is_empty(), "{}", s.name);
        }
    }
}
