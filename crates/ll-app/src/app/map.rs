//! The street map window (PLAN M7, UI_DESIGN §4.2): a layered map of a
//! place's roads from an OpenStreetMap export, live as it's set up
//! ([`Preview`]). Choose or drop the `.osm` file, drag the map to where it
//! should be, scroll to take in more or less, and make the piece: it opens
//! in the editor with LL Studio's frame.

use super::canvas::paint;
use super::document::{Opening, Want};
use super::preview::{Preview, Problem, Settings, Stamp, kept, placed, stamp};
use super::tools::file_row;
use super::{App, THICKNESS, document_of, stock, um};
use crate::controls::{Controls, Tip, amount, dragged, tally};
use crate::theme::{self, colors};
use crate::{dialogs, io};
use eframe::egui;
use egui::{
    Align, Align2, CursorIcon, FontId, Label, Layout, Pos2, Rect, Sense, Shape, Stroke, TextEdit,
    Ui, UiBuilder, Vec2, vec2,
};
use ll_engine::byo;
use ll_engine::streetmap::{self, Drawn, Map, Names, Which};
use ll_gen::family::Grain;
use ll_gen::recipe::Wood;
use ll_io::osm::Osm;
use ll_model::geo::Road;
use ll_model::project::{Assembly, Document};
use std::sync::Arc;
use std::time::Duration;

/// How far a map can reach from its middle to its edge, m.
const REACH: core::ops::RangeInclusive<f64> = 50.0..=20_000.0;

/// The hand that moves the map is at rest once it hasn't for this long (ms).
const AT_REST: u64 = 150;

/// The window's settings, and the map they make.
pub(super) struct MapState {
    /// The `.osm` file.
    pub(super) path: String,
    /// A part of the area in the file, not all of it.
    part: bool,
    /// Metres from the part's centre to the map's edge.
    radius: f64,
    /// The part's centre as typed, "lat,lon" (empty: the area's middle).
    centre: String,
    /// Layers, 2–4.
    layers: u32,
    /// Scored along the bottom of the frame (empty: none).
    pub(super) title: String,
    /// Which roads have their names on them.
    names: Which,
    pub(super) preview: Option<Preview<Place>>,
    /// When it was last dragged or zoomed (Unix ms).
    moved: u64,
}

impl Default for MapState {
    fn default() -> Self {
        Self {
            path: String::new(),
            part: false,
            radius: 500.0,
            centre: String::new(),
            layers: 3,
            title: String::new(),
            names: Which::None,
            preview: None,
            moved: 0,
        }
    }
}

/// "lat,lon" as degrees, if it reads and is on the map.
fn centre_of(text: &str) -> Option<(f64, f64)> {
    let (a, b) = text.split_once(',')?;
    let (la, lo) = (a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?);
    (la.abs() <= 85.0 && lo.abs() <= 180.0).then_some((la, lo))
}

/// What a map shows of the world.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    /// Its middle (lat, lon), degrees.
    centre: (f64, f64),
    /// Metres from there to the window's edge.
    reach: f64,
}

impl Look {
    /// The same with its middle moved by so many metres east and south, but
    /// not out of what `osm` has.
    fn moved(self, (by_east, by_south): (f64, f64), osm: &Osm) -> Self {
        let (north, east) = streetmap::degree(self.centre.0);
        let mut to = (
            self.centre.0 - by_south / north,
            self.centre.1 + by_east / east,
        );
        if let Some((s, w, n, e)) = osm.bounds {
            to = (to.0.clamp(s, n.max(s)), to.1.clamp(w, e.max(w)));
        }
        Self { centre: to, ..self }
    }
}

/// What a map is made from.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Place {
    path: String,
    /// Not all that's in the file: the middle as typed, and how many metres
    /// it reaches from there.
    part: Option<(String, f64)>,
    layers: u32,
    mm: i32,
    title: String,
    names: Which,
    wood: Wood,
    grain: Grain,
}

/// What a map was made of, and what there's to say about it.
pub(super) struct Mapped {
    path: String,
    osm: Arc<Osm>,
    look: Look,
    notes: Vec<String>,
}

/// The file that was read last, the map that was made last and the names on
/// it: another title is lettered on the same one.
#[derive(Default)]
pub(super) struct Atlas {
    file: Option<(Stamp, Arc<Osm>)>,
    drawn: Option<((Stamp, Place), (Look, Drawn))>,
    names: Option<((Stamp, Place), Names)>,
}

impl Place {
    /// What it shows of what the file has.
    fn look(&self, osm: &Osm) -> Result<Look, String> {
        let (s, w, n, e) = osm.bounds.unwrap_or((0.0, 0.0, 0.0, 0.0));
        let middle = (f64::midpoint(s, n), f64::midpoint(w, e));
        let Some((typed, reach)) = &self.part else {
            let (north, east) = streetmap::degree(middle.0);
            let reach = ((n - s) / 2.0 * north).min((e - w) / 2.0 * east);
            return Ok(Look {
                centre: middle,
                reach: reach.max(*REACH.start()),
            });
        };
        let centre = if typed.is_empty() {
            middle
        } else {
            centre_of(typed)
                .ok_or("The centre is latitude,longitude in degrees, e.g. 51.5074,-0.1278")?
        };
        Ok(Look {
            centre,
            reach: *reach,
        })
    }

    fn map(&self, look: Look) -> Map {
        Map {
            w: self.mm * 1_000,
            h: 0,
            rim: byo::BORDER,
            centre: look.centre,
            radius_m: look.reach,
            layers: self.layers,
            wall: self.wood.wall,
            min_gap: self.wood.min_gap,
            grain: self.grain,
        }
    }

    fn draw(&self, osm: &Osm) -> Result<(Look, Drawn), String> {
        let look = self.look(osm)?;
        let drawn = streetmap::layers(&osm.roads, &osm.water, &self.map(look))?;
        Ok((look, drawn))
    }
}

impl Settings for Place {
    type Kept = Atlas;
    type Also = Mapped;

    fn make(&self, atlas: &mut Atlas) -> Result<(Document, Mapped), Problem> {
        if self.path.is_empty() {
            return Err(Problem::Missing(
                "Choose the .osm file you exported from openstreetmap.org, or drop it here.",
            ));
        }
        let at = stamp(&self.path);
        let osm = kept(&mut atlas.file, at.clone(), || {
            let read = ll_io::osm::read(&io::read_text(&self.path)?);
            read.map(Arc::new).map_err(|e| e.to_string())
        })?;
        let untitled = Self {
            title: String::new(),
            ..self.clone()
        };
        let bare = Self {
            names: Which::None,
            ..untitled.clone()
        };
        let (look, drawn) = kept(&mut atlas.drawn, (at.clone(), bare), || self.draw(osm))?;
        let names = kept(&mut atlas.names, (at, untitled), || {
            let map = self.map(*look);
            let (roads, called) = (&osm.roads, &osm.called);
            Ok(streetmap::street_names(
                roads, called, self.names, drawn, &map,
            ))
        })?;
        let assembly = Assembly::Spaced {
            gap: um(2 * THICKNESS),
        };
        let opts = byo::Opts {
            frame: byo::Frame::Border,
            bridge: drawn.bridge,
            across: None,
        };
        let mut piece = byo::piece(&drawn.layers, assembly, opts)?.piece;
        names.onto(&mut piece);
        if !self.title.is_empty()
            && let Some(front) = piece.layers.last_mut()
            && let Some(band) = Arc::make_mut(front).bands.first_mut()
        {
            *band = ll_model::imported::with_title(band, &self.title, true);
        }
        let name = if self.title.is_empty() {
            "Street map".to_owned()
        } else {
            format!("Street map: {}", self.title)
        };
        let credit = Some(ll_io::osm::CREDIT.to_owned());
        let told = drawn.notes.iter().cloned();
        let mapped = Mapped {
            path: self.path.clone(),
            osm: Arc::clone(osm),
            look: *look,
            notes: told.chain(names.note.clone()).chain(credit).collect(),
        };
        Ok((document_of(piece, &name), mapped))
    }
}

/// Paints the roads of `osm` where `map` will have them, over the window of
/// the piece that's in the picture: at `middle`, so many points to a µm, in
/// the colour `tone`.
fn sketch(ui: &Ui, osm: &Osm, map: &Map, (middle, scale): (Pos2, f32), tone: [f32; 3]) {
    let ink = |k: f32| paint(tone.map(|v| v * k));
    #[expect(clippy::cast_precision_loss, reason = "µm on a piece")]
    let window = (map.w / 2 - map.rim) as f32 * scale;
    ui.painter().circle_filled(middle, window, ink(0.5));
    for s in streetmap::sketch(&osm.roads, map) {
        #[expect(clippy::cast_possible_truncation, reason = "µm to points")]
        let at = |&(x, y): &(f64, f64)| middle + vec2(x as f32, y as f32) * scale;
        let through = matches!(s.road, Road::Major | Road::Main);
        #[expect(clippy::cast_possible_truncation, reason = "µm to points")]
        let line = Stroke::new(
            s.width as f32 * scale,
            ink(if through { 0.95 } else { 0.75 }),
        );
        let places = s.line.iter().map(at).collect();
        ui.painter().add(Shape::line(places, line));
    }
}

impl App {
    /// How far a map is let reach, m: to the farthest corner of what the
    /// file has.
    fn most(&self) -> f64 {
        let made = self.map.preview.as_ref().and_then(Preview::newest);
        let bounds = made.and_then(|of| of.also.osm.bounds);
        bounds.map_or(*REACH.end(), |(s, w, n, e)| {
            let (north, east) = streetmap::degree(f64::midpoint(s, n));
            let corner = libm::hypot((n - s) / 2.0 * north, (e - w) / 2.0 * east);
            // (Nor less far than it's set to, if that was another file's.)
            corner
                .max(self.map.radius)
                .clamp(500.0, *REACH.end())
                .ceil()
        })
    }

    /// What the window's settings ask for.
    fn place(&self) -> Place {
        let m = &self.map;
        Place {
            path: m.path.trim().to_owned(),
            part: m.part.then(|| (m.centre.trim().to_owned(), m.radius)),
            layers: m.layers.clamp(2, 4),
            // The New piece window's size, which can be an ornament's.
            mm: self.new.mm.clamp(120, 290),
            title: m.title.trim().to_owned(),
            names: m.names,
            wood: self.usual_walls(),
            grain: self.usual_grain(),
        }
    }

    /// The window's body: what there's to choose on the left, the map itself
    /// on the right.
    pub(super) fn map_body(&mut self, ui: &mut Ui) {
        self.halves(ui, Self::map_settings, Self::map_picture);
    }

    fn map_settings(&mut self, ui: &mut Ui) {
        ui.label("The roads of a place, in layers: the main roads stand proud at the front, and the sea, lakes and rivers are cut through the back.");
        let words = (
            "Map file",
            "an OpenStreetMap export (.osm)",
            "On openstreetmap.org, move to the place, click Export and save the .osm file. You can also drop it on the window",
        );
        if file_row(ui, words, &mut self.map.path) {
            self.want_file(Want::Map);
        }
        let most = self.most();
        let m = &mut self.map;
        ui.row("Area", |ui, _| {
            ui.choose(
                &mut m.part,
                &[
                    (
                        false,
                        None,
                        "All of it",
                        "The widest circle in the area you exported",
                    ),
                    (
                        true,
                        None,
                        "Part of it",
                        "A circle round a place in it: drag the map there, and scroll to take in more or less",
                    ),
                ],
            );
        });
        if m.part {
            ui.row("Centre", |ui, id| {
                let e = TextEdit::singleline(&mut m.centre).hint_text("the middle of the area");
                ui.field(e)
                    .labelled_by(id)
                    .tip("Latitude,longitude in degrees, such as 51.5074,-0.1278");
            });
            let reach = (
                "Reaches",
                "From the centre to the map's edge, on the ground",
            );
            amount(ui, reach, &mut m.radius, *REACH.start()..=most, (0, " m"));
        }
        let size = ("Size", "The piece's diameter");
        let mut mm = f64::from(self.new.mm.clamp(120, 290));
        if amount(ui, size, &mut mm, 120.0..=290.0, (0, " mm")) {
            #[expect(clippy::cast_possible_truncation, reason = "120 to 290")]
            let mm = mm.round() as i32;
            self.new.mm = mm;
        }
        tally(ui, ("Layers", ""), &mut m.layers, 2..=4);
        ui.row("Title", |ui, id| {
            let e = TextEdit::singleline(&mut m.title).hint_text("none");
            ui.field(e)
                .labelled_by(id)
                .tip("The place's name, scored along the bottom of the frame");
        });
        ui.row("Street names", |ui, _| {
            ui.choose(
                &mut m.names,
                &[
                    (Which::None, None, "None", ""),
                    (
                        Which::Main,
                        None,
                        "Main roads",
                        "Scored along the motorways and main roads, in single lines",
                    ),
                    (
                        Which::All,
                        None,
                        "All",
                        "Along the streets as well, wherever there's room",
                    ),
                ],
            );
        });
        ui.add_space(4.0);
        self.map_facts(ui);
    }

    /// What the map that's shown takes to make, and what there's to say
    /// about it.
    fn map_facts(&mut self, ui: &mut Ui) {
        let job = self.usual_job();
        let Some(p) = &mut self.map.preview else {
            return;
        };
        p.facts(ui, job);
        // What's wrong isn't with the one that's still in the picture.
        let Some((of, _)) = p.piece().filter(|_| p.problem().is_none()) else {
            return;
        };
        let layers = &of.doc.project.piece.layers;
        let names: Vec<&str> = layers.iter().filter_map(|l| l.name.as_deref()).collect();
        let names = format!("Back to front: {}", names.join(", "));
        for n in std::iter::once(&names).chain(&of.also.notes) {
            ui.add(Label::new(theme::small(n, ui)).wrap());
        }
    }

    /// The map, kept up with what's chosen; or how to come by one.
    fn map_picture(&mut self, ui: &mut Ui, (rect, enter): (Rect, bool)) {
        let ground = colors(ui).canvas;
        ui.painter().rect_filled(rect, 0.0, ground);
        let ctx = ui.ctx().clone();
        let (place, limits) = (self.place(), self.usual_limits());
        let asking = self.work.asking.is_some();
        let on_its_way = (self.map.moved + AT_REST).saturating_sub(io::now_ms());
        let p = (self.map.preview).get_or_insert_with(|| Preview::new(&ctx));
        // While it's being moved there's the sketch to go by; each map would
        // only keep the last one waiting.
        if on_its_way > 0 {
            ctx.request_repaint_after(Duration::from_millis(on_its_way));
        } else if !asking {
            p.follow(place.clone(), limits, &ctx);
        }
        if enter {
            p.want();
        }
        let n = p.piece().map_or(0, |p| p.0.doc.project.piece.layers.len());
        let stock = self.usual_stock(n, None);
        let tones = stock.map_or_else(Vec::new, |s| stock::tones(&s));
        let board = (self.thickness(), !self.shell.grain_y);
        let Some(p) = &self.map.preview else {
            return;
        };
        let gpu = (&mut self.preview_gpu, self.render_state.as_ref());
        let seen = p.show(ui, gpu, (rect, ground), &tones, board, None);
        // The file of the map that's asked for has been read.
        let known = p.newest().filter(|of| of.also.path == place.path);
        let mut look = None;
        if let Some(of) = known
            && let Ok(now) = place.look(&of.also.osm)
        {
            look = Some((now, Arc::clone(&of.also.osm)));
            let map = place.map(now);
            let shown = p.piece().map(|(of, _)| of.also.look);
            if seen && shown != Some(now) {
                let at = placed(rect, map.w);
                let tone = tones.last().copied().unwrap_or([0.5; 3]);
                sketch(ui, &of.also.osm, &map, at, tone);
            }
        }
        p.wheel(ui, rect);
        if let Some((look, osm)) = look {
            self.move_map(ui, rect, (look, place.mm), &osm);
        } else if place.path.is_empty() {
            self.how_to_get_one(ui, rect);
        }
    }

    /// Dragging moves the map, and scrolling or a pinch takes in more or
    /// less of the place, as on the canvas: what's under the pointer stays
    /// there.
    fn move_map(&mut self, ui: &Ui, rect: Rect, (now, mm): (Look, i32), osm: &Osm) {
        let c = colors(ui);
        let at = rect.center_bottom() - vec2(0.0, 6.0);
        let words = "Drag to move the map, scroll to take in more or less";
        ui.painter().text(
            at,
            Align2::CENTER_BOTTOM,
            words,
            FontId::proportional(12.0),
            c.secondary,
        );
        let r = ui.interact(rect, ui.scope_id().with("map"), Sense::drag());
        ui.ctx().accesskit_node_builder(r.id, |n| {
            n.set_role(egui::Role::Image);
            n.set_label("The map");
        });
        let r = if r.dragged() {
            r.on_hover_and_drag_cursor(CursorIcon::Grabbing)
        } else {
            r.on_hover_cursor(CursorIcon::Grab)
        };
        let (middle, scale) = placed(rect, mm * 1_000);
        // Metres to a point.
        let window = f64::from(mm * 500 - byo::BORDER) * f64::from(scale);
        let far = |v: Vec2, reach: f64| {
            let m = reach / window;
            (f64::from(v.x) * m, f64::from(v.y) * m)
        };
        let mut to = now;
        let by = dragged(&r);
        if by != Vec2::ZERO {
            to = to.moved(far(-by, now.reach), osm);
        }
        if let Some(p) = r.hover_pos() {
            let (dy, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let factor = f64::from(pinch * libm::expf(dy * 0.0015));
            if (factor - 1.0).abs() > 1e-4 {
                let reach = (now.reach / factor).clamp(*REACH.start(), self.most());
                to.reach = reach;
                to = to.moved(far(p - middle, now.reach - reach), osm);
            }
        }
        if to != now {
            let m = &mut self.map;
            m.centre = format!("{:.6}, {:.6}", to.centre.0, to.centre.1);
            (m.part, m.radius, m.moved) = (true, to.reach, io::now_ms());
            ui.ctx().request_repaint();
        }
    }

    /// In the map's place while there's no file: how to come by one.
    fn how_to_get_one(&mut self, ui: &mut Ui, rect: Rect) {
        let size = vec2((rect.width() - 48.0).min(300.0), 150.0);
        let at = Rect::from_center_size(rect.center(), size);
        let layout = Layout::top_down(Align::Center);
        let mut choose = false;
        ui.scope_builder(UiBuilder::new().max_rect(at).layout(layout), |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            let words = "Move to the place on openstreetmap.org, click Export, and save the .osm file. Then drop it here.";
            ui.add(Label::new(words).wrap());
            ui.hyperlink_to(
                "Open openstreetmap.org",
                "https://www.openstreetmap.org/export",
            );
            choose = dialogs::SYSTEM && ui.button("Choose the map file…").clicked();
        });
        if choose {
            self.want_file(Want::Map);
        }
    }

    pub(super) fn map_foot(&mut self, ui: &mut Ui) {
        let Some(p) = &mut self.map.preview else {
            return;
        };
        let button = ("Make the map", "Open it in the editor (Enter)");
        let about = "The wood, the title and the marks can be changed afterwards too; the place, the size, the layers and the street names only here.";
        p.foot(ui, button, "Making it…", about);
        // The window closes once the piece is open: an unsaved one asks
        // first, and can be kept.
        if let Some((fresh, worked)) = p.take() {
            let opening = Opening::made(fresh.doc.clone()).worked_out(worked);
            self.open_piece(opening.saying(format!("Street map made. {}.", ll_io::osm::CREDIT)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{self, click, until};
    use super::super::window::Window;
    use super::super::{Screen, View};
    use super::*;
    use egui::pos2;
    use egui_kittest::kittest::Queryable as _;

    #[test]
    fn a_centre_reads_as_degrees() {
        assert_eq!(centre_of(" 51.5, -0.12 "), Some((51.5, -0.12)));
        assert_eq!(centre_of("95,0"), None);
        assert_eq!(centre_of("51.5"), None);
    }

    /// The export of a town: streets 100 m apart round 51.5, 0, a main road
    /// across, and a lake 160 m wide that the streets cross. The main road and
    /// the streets across have names.
    fn gridton(name: &str) -> String {
        let (north, east) = streetmap::degree(51.5);
        let at = |x: f64, y: f64| (51.5 + 100.0 * y / north, 100.0 * x / east);
        let (mut nodes, mut ways, mut id) = (String::new(), String::new(), 0);
        let mut way = |line: &[(f64, f64)], ring: bool, tags: &[(&str, &str)]| {
            let first = id + 1;
            let mut refs = String::new();
            for &(x, y) in line {
                id += 1;
                let (lat, lon) = at(x, y);
                nodes.push_str(&format!(
                    "<node id=\"{id}\" lat=\"{lat:.7}\" lon=\"{lon:.7}\"/>\n"
                ));
                refs.push_str(&format!("<nd ref=\"{id}\"/>"));
            }
            if ring {
                refs.push_str(&format!("<nd ref=\"{first}\"/>"));
            }
            let tags = tags.iter();
            let tags: String = tags
                .map(|(k, v)| format!("<tag k=\"{k}\" v=\"{v}\"/>"))
                .collect();
            ways.push_str(&format!("<way id=\"{first}\">{refs}{tags}</way>\n"));
        };
        for k in -6..=6 {
            let f = f64::from(k);
            let street = ("highway", "residential");
            let name = format!("Street {}", k + 7);
            way(&[(-7.0, f), (7.0, f)], false, &[street, ("name", &name)]);
            way(&[(f, -7.0), (f, 7.0)], false, &[street]);
        }
        let main = [("highway", "primary"), ("name", "High Street")];
        way(&[(-7.0, 0.5), (7.0, 0.5)], false, &main);
        let lake: Vec<(f64, f64)> = (0..24)
            .map(|k| f64::from(k) * core::f64::consts::TAU / 24.0)
            .map(|a| (1.5 + 0.8 * libm::cos(a), -1.5 + 0.8 * libm::sin(a)))
            .collect();
        way(&lake, true, &[("natural", "water")]);
        let osm = format!("<osm version=\"0.6\">\n{nodes}{ways}</osm>\n");
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/test-map");
        io::write_bytes(dir, name, osm.as_bytes()).unwrap()
    }

    fn preview(app: &App) -> &Preview<Place> {
        app.map.preview.as_ref().unwrap()
    }

    /// The window with that town in it, as far as `m` metres from its middle.
    fn window(name: &str, m: f64) -> testing::Window {
        let mut h = testing::window();
        h.state_mut().open_window(Window::StreetMap);
        h.state_mut().map.path = gridton(name);
        (h.state_mut().map.part, h.state_mut().map.radius) = (true, m);
        until(&mut h, "the map", |a| preview(a).settled());
        h
    }

    #[test]
    fn the_street_map_window_makes_a_map_from_an_osm_file() {
        let mut h = window("grid.osm", 500.0);
        let _ = h.get_by_label("Back to front: Back plate, Streets, Main roads");
        h.state_mut().map.title = "Gridton".to_owned();
        until(&mut h, "its title", |a| {
            let of = preview(a).newest().unwrap();
            preview(a).settled() && of.doc.project.name == "Street map: Gridton"
        });
        click(&mut h, "Make the map");
        let app = h.state();
        assert_eq!(app.screen, Screen::Editor);
        assert!(app.windows.top().is_none() && app.map.preview.is_none());
        // It's the one that was shown, all of it worked out.
        let (rev, lod, _) = app.eval.as_ref().unwrap();
        assert_eq!((*rev, *lod), (app.rev, ll_engine::key::Lod::Full));
        let layers = app.doc.project.piece.layers.iter();
        let names: Vec<_> = layers.map(|l| l.name.as_deref()).collect();
        let are = ["Back plate", "Streets", "Main roads"].map(Some);
        assert_eq!(names, are);
        // The lake is a hole in the plate, which gets bars where it needs
        // them; the roads get none.
        let bands = |l: usize| &app.doc.project.piece.layers[l].bands[0];
        assert_eq!(ll_model::imported::rings(bands(0)).unwrap().len(), 2);
        let bridged = [0, 1, 2].map(|l| ll_model::imported::bridged(bands(l)));
        assert_eq!(bridged, [true, false, false]);
        let titled = [0, 1, 2].map(|l| ll_model::imported::title(bands(l)).is_some());
        assert_eq!(titled, [false, false, true]);
        let said = app.notices.last();
        assert!(said.contains("OpenStreetMap"), "{said}");
        assert_eq!(app.doc.project.name, "Street map: Gridton");
        assert_eq!(app.view, View::Stack);
    }

    /// Dragged or zoomed, what's under the pointer stays under it; and once
    /// the hand is at rest that's the map.
    #[test]
    fn the_map_is_dragged_and_zoomed_in_its_picture() {
        let mut h = window("drag.osm", 400.0);
        let rect = h.get_by_label("The map").rect();
        let look = |a: &App| a.place().look(&preview(a).newest().unwrap().also.osm);
        // Which place it has at `p`, m east and south of the town's middle.
        let under = |a: &App, p: Pos2| {
            let look = look(a).unwrap();
            let (middle, scale) = placed(rect, a.place().mm * 1_000);
            let window = f64::from(a.place().mm * 500 - byo::BORDER) * f64::from(scale);
            let (north, east) = streetmap::degree(51.5);
            let m = look.reach / window;
            [
                look.centre.1 * east + f64::from(p.x - middle.x) * m,
                (51.5 - look.centre.0) * north + f64::from(p.y - middle.y) * m,
            ]
        };
        let near = |a: [f64; 2], b: [f64; 2]| libm::hypot(a[0] - b[0], a[1] - b[1]) < 2.0;
        let from = rect.center() + vec2(20.0, -30.0);
        let to = from + vec2(-60.0, 45.0);
        let there = under(h.state(), from);
        h.hover_at(from);
        h.drag_at(from);
        h.run_steps(2);
        for k in 1..=5_u8 {
            h.hover_at(from + (to - from) * (f32::from(k) / 5.0));
            h.run_steps(1);
        }
        h.drop_at(to);
        h.run_steps(2);
        let now = under(h.state(), to);
        assert!(near(now, there), "{there:?}, then {now:?}");
        assert!(h.state().map.centre.starts_with("51.5"));
        let rest = |h: &mut testing::Window| {
            until(h, "the map there", |a| {
                let shown = preview(a).piece().map(|(of, _)| of.also.look);
                preview(a).settled() && shown == look(a).ok()
            });
        };
        rest(&mut h);
        // Closer, round a place away from the middle.
        let at = rect.center() + vec2(70.0, 40.0);
        let (there, was) = (under(h.state(), at), look(h.state()).unwrap().reach);
        h.hover_at(at);
        h.run_steps(1);
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, 200.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::NONE,
        });
        h.run_steps(40);
        let now = under(h.state(), at);
        assert!(look(h.state()).unwrap().reach < 0.9 * was);
        assert!(near(now, there), "{there:?}, then {now:?}");
        rest(&mut h);
        // Not out of what the file has.
        let osm = Osm {
            bounds: Some((51.0, 0.0, 52.0, 1.0)),
            ..Osm::default()
        };
        let look = Look {
            centre: (51.9, 0.5),
            reach: 100.0,
        };
        let to = look.moved((1e3, -1e6), &osm).centre;
        assert!(to.0 <= 52.0 && to.1 > 0.5 && to.1 < 0.6, "{to:?}");
        assert!(rect.contains(pos2(at.x, at.y)));
    }

    /// Pressed before the map is made, it opens as soon as it is; and what's
    /// wrong is said beside the button.
    #[test]
    fn a_press_waits_for_the_map() {
        let mut h = testing::window();
        h.state_mut().open_window(Window::StreetMap);
        h.run_steps(3);
        let missing = "Choose the .osm file you exported from openstreetmap.org, or drop it here.";
        until(&mut h, "what's missing", |a| {
            preview(a).problem() == Some(&Problem::Missing(missing))
        });
        let _ = h.get_by_label("Open openstreetmap.org");
        h.state_mut().map.path = "/nowhere/town.osm".to_owned();
        until(
            &mut h,
            "why not",
            |a| matches!(preview(a).problem(), Some(Problem::Wrong(w)) if w.contains("town.osm")),
        );
        h.state_mut().map.path = gridton("press.osm");
        h.run_steps(1);
        h.state_mut().map.preview.as_mut().unwrap().want();
        until(&mut h, "the piece", |a| a.screen == Screen::Editor);
        assert_eq!(h.state().doc.project.name, "Street map");
    }

    /// Enter in a box ends what's typed there; the next one makes the map.
    #[test]
    fn enter_in_a_box_only_ends_what_was_typed() {
        use egui::{Event, Key, Role};
        let mut h = window("enter.osm", 500.0);
        // (Asked for, it would open as soon as it's made.)
        let still_there = |h: &mut testing::Window| {
            h.run_steps(1);
            until(h, "the map", |a| {
                a.map.preview.as_ref().is_none_or(Preview::settled)
            });
            h.run_steps(2);
            assert_eq!(h.state().windows.top(), Some(Window::StreetMap));
        };
        h.get_by_role_and_label(Role::SpinButton, "Reaches").click();
        h.run_steps(2);
        h.event(Event::Text("450".to_owned()));
        h.run_steps(2);
        h.key_press(Key::Enter);
        still_there(&mut h);
        assert!((h.state().map.radius - 450.0).abs() < 1e-6);
        h.get_by_role_and_label(Role::TextInput, "Title").click();
        h.run_steps(2);
        h.event(Event::Text("Gridton".to_owned()));
        h.run_steps(2);
        h.key_press(Key::Enter);
        still_there(&mut h);
        assert_eq!(h.state().map.title, "Gridton");
        h.key_press(Key::Enter);
        until(&mut h, "the piece", |a| a.screen == Screen::Editor);
        assert_eq!(h.state().doc.project.name, "Street map: Gridton");
    }

    /// Which roads have their names on them is chosen under the title; they
    /// can be switched off in the editor, layer by layer.
    #[test]
    fn the_roads_names_are_written_on_them() {
        use ll_model::imported::named;
        let mut h = window("names.osm", 500.0);
        let on = |a: &App| -> Vec<Option<bool>> {
            let of = preview(a).newest().unwrap();
            let layers = of.doc.project.piece.layers.iter();
            layers.map(|l| named(&l.bands[0])).collect()
        };
        assert_eq!(on(h.state()), [None, None, None]);
        click(&mut h, "Main roads");
        until(&mut h, "the main road's", |a| {
            preview(a).settled() && on(a) == [None, None, Some(true)]
        });
        let _ = h.get_by_label("1 road named");
        click(&mut h, "All");
        until(&mut h, "the streets'", |a| {
            preview(a).settled() && on(a) == [None, Some(true), Some(true)]
        });
        let _ = h.get_by_label_contains("roads named");
        click(&mut h, "Make the map");
        click(&mut h, "3 Front, Main roads");
        testing::drawn(&mut h);
        let scored = |a: &App| {
            let (_, _, e) = a.eval.as_ref().unwrap();
            let on = e.layers.iter().map(|l| l.geom.layer().score.len());
            on.collect::<Vec<_>>()
        };
        let was = scored(h.state());
        assert!(was[0] == 0 && was[1] > 50 && was[2] > 10, "{was:?}");
        click(&mut h, "Street names");
        until(&mut h, "the layer without", |a| scored(a)[2] == 0);
        assert_eq!(scored(h.state()), [0, was[1], 0]);
        click(&mut h, "Street names");
        until(&mut h, "them again", |a| scored(a) == was);
    }

    /// Another setting doesn't read the file again, nor another title draw
    /// the map again or place the names again.
    #[test]
    fn what_was_read_and_drawn_is_kept() {
        let app = testing::window_with(|a| {
            a.map.path = gridton("kept.osm");
            (a.map.part, a.map.radius) = (true, 500.0);
        });
        let place = app.state().place();
        let mut atlas = Atlas::default();
        let (_, first) = place.make(&mut atlas).unwrap();
        let drawn = atlas.drawn.clone();
        let named = Place {
            names: Which::All,
            ..place.clone()
        };
        let (_, second) = named.make(&mut atlas).unwrap();
        assert!(Arc::ptr_eq(&first.osm, &second.osm));
        assert!(atlas.drawn == drawn && drawn.is_some());
        let names = atlas.names.clone();
        assert!(names.as_ref().unwrap().1.lines[2].len() > 10);
        let titled = Place {
            title: "Gridton".to_owned(),
            ..named
        };
        let (doc, _) = titled.make(&mut atlas).unwrap();
        assert!(atlas.drawn == drawn && atlas.names == names);
        assert_eq!(doc.project.name, "Street map: Gridton");
        let fewer = Place { layers: 2, ..place };
        let (doc, third) = fewer.make(&mut atlas).unwrap();
        assert!(Arc::ptr_eq(&first.osm, &third.osm));
        assert_eq!(doc.project.piece.layers.len(), 2);
        assert!(atlas.drawn != drawn);
    }
}
