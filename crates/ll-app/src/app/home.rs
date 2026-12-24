//! Home (UI_DESIGN §3.5): New piece and Open, what everything's set to, your
//! first cut, your projects with their pictures (those in the LL Studio
//! folder and those opened lately, newest first), samples, and everything
//! else there is to make.

use super::document::{Asking, Leave, Opening, ago};
use super::notices::Do;
use super::pictures::{Of, Pictures};
use super::tools::Tool;
use super::window::Window;
use super::wood::sheet_words;
use super::{App, Style, made_document, new_document, um};
use crate::controls::{
    BESIDE, Controls, IconButton, PrimaryWith, Tone, across, elided, grid, keys_of,
};
use crate::icon::Icon;
use crate::io::{self, Found};
use crate::theme::{self, colors, over, small, strong};
use eframe::egui;
use egui::{
    Align, Button, Frame, Id, Layout, Margin, Popup, Rect, Response, RichText, Role, Sense, Stroke,
    StrokeKind, TextStyle, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};
use ll_gen::recipe::Wood;
use ll_model::profiles::Calibration;
use ll_model::project::Document;
use ll_model::recipe::Recipe;
use ll_model::words::count;
use std::path::PathBuf;

/// How wide the page gets, and the room beside it in a narrow window.
const PAGE: f32 = 1360.0;
/// Between two cards, and between two sections.
const GAP: f32 = 10.0;
const SECTION: f32 = 22.0;
/// How narrow a card with a picture gets, and the words under the picture.
const LEAST: f32 = 158.0;
const WORDS: f32 = 60.0;
/// The rows of projects there are before "Show all".
const ROWS: usize = 2;
/// How often the folder is looked at for projects, s.
const LOOK: f64 = 2.0;

/// A piece that's ready to open.
#[derive(Clone, Copy)]
struct Sample {
    name: &'static str,
    style: Style,
    layers: u32,
    mm: i32,
    glued: bool,
    backlit: bool,
}

/// `layers` spaced layers of `style`, `mm` across.
const fn spaced(name: &'static str, style: Style, layers: u32, mm: i32) -> Sample {
    Sample {
        name,
        style,
        layers,
        mm,
        glued: false,
        backlit: false,
    }
}

const SAMPLES: [Sample; 8] = [
    spaced("Spaced mandala", Style::Lace, 7, 260),
    spaced("Rosette mandala", Style::Rosette, 7, 260),
    spaced("Islamic stars", Style::Islamic, 7, 260),
    Sample {
        glued: true,
        ..spaced("Glued mandala", Style::Aligned, 7, 260)
    },
    spaced("Vortex", Style::Vortex, 5, 220),
    Sample {
        backlit: true,
        ..spaced("Backlit rose window", Style::Tracery, 6, 260)
    },
    spaced("Mountain landscape", Style::Landscape, 6, 280),
    spaced("Doyle bowl", Style::Doyle, 5, 240),
];

/// Your first cut ②: a small piece that fits one sheet. It's pictured
/// after the samples.
const FIRST: Sample = spaced("Small rose window", Style::Tracery, 3, 130);
const FIRST_PICTURE: usize = SAMPLES.len();

impl Sample {
    fn make(self, wood: Wood) -> Document {
        // Its layers are all of wood: a diffuser comes on top.
        let layers = self.layers + self.style.wooden_layers(self.backlit).1;
        let recipe = Recipe {
            backlit: self.backlit,
            ..Recipe::new(self.style.id(), layers, um(self.mm * 1_000))
        };
        let mut doc = made_document(recipe, self.glued, wood)
            .unwrap_or_else(|| new_document(self.layers, self.mm, self.style, self.glued, wood));
        std::sync::Arc::make_mut(&mut doc.project).name = self.name.to_owned();
        doc
    }

    /// "7 layers, 260 mm".
    fn about(self) -> String {
        let layers = usize::try_from(self.layers).unwrap_or(0);
        format!("{}, {} mm", count(layers, "layer"), self.mm)
    }
}

/// Whether `name` is one a new piece starts with: its style's or its
/// sample's, numbered or not.
pub(super) fn given(name: &str) -> bool {
    let plain = name
        .trim_end_matches(|c: char| c.is_ascii_digit())
        .trim_end();
    Style::ALL.iter().any(|s| s.name() == plain)
        || SAMPLES.iter().chain([&FIRST]).any(|s| s.name == plain)
}

/// The samples, and the first piece to cut, as they're pictured.
pub(super) fn samples() -> Vec<Document> {
    let all = SAMPLES.iter().chain([&FIRST]);
    all.map(|s| s.make(Wood::PLY)).collect()
}

/// The projects there are, as last looked at, newest first.
#[derive(Default)]
pub(super) struct Projects {
    found: Vec<Found>,
    /// Discarded work can still be brought back.
    discarded: bool,
    /// The two pieces of Your first cut have been exported.
    cut: [bool; 2],
    /// Your first cut was asked for: it's shown though all of it's done.
    asked: bool,
    /// The folder and the recent files that was, and when (egui's time, s).
    of: (String, Vec<String>),
    at: Option<f64>,
    /// Every one is shown, not the first rows alone.
    all: bool,
}

impl Projects {
    /// Looks again on the next frame: something was saved, copied or
    /// renamed.
    pub(super) fn changed(&mut self) {
        self.at = None;
    }

    /// The `n` saved last.
    pub(super) fn newest(&self, n: usize) -> impl Iterator<Item = &Found> {
        self.found.iter().take(n)
    }
}

/// What a project's menu does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Open,
    Duplicate,
    Rename,
    Show,
    TakeOff,
}

/// What else there is to make.
#[derive(Clone, Copy)]
enum Maker {
    Window(Window),
    Tool(Tool),
}

/// The makers, with their icon, name and a line about each.
fn makers() -> Vec<(Maker, Icon, &'static str, &'static str)> {
    let window = |w, icon, name, about| (Maker::Window(w), icon, name, about);
    let tools = Tool::ALL.map(|t| (Maker::Tool(t), t.icon(), t.name(), t.about()));
    let mut all = vec![window(
        Window::StreetMap,
        Icon::MAP_TRIFOLD,
        "Street map",
        "A place's roads in layers, lakes and rivers cut through, from an OpenStreetMap export",
    )];
    all.extend(tools);
    all.push(window(
        Window::Import,
        Icon::FILE_SVG,
        "Import layers",
        "Your own SVG drawing, cut as it's drawn: one file with its layers, or a file for each",
    ));
    all
}

/// A section's name, and what stands at the end of its line.
fn heading(ui: &mut Ui, name: &str, end: impl FnOnce(&mut Ui)) {
    ui.add_space(SECTION);
    ui.horizontal(|ui| {
        let name = RichText::new(name).text_style(TextStyle::Heading);
        ui.label(name);
        ui.with_layout(Layout::right_to_left(Align::Center), end);
    });
    ui.add_space(6.0);
}

/// The ground of a card, as the mouse and the keyboard find it.
fn card_ground(ui: &Ui, rect: Rect, r: &Response, rest: f32) {
    let c = colors(ui);
    let k = if r.is_pointer_button_down_on() {
        rest + 0.10
    } else if ui.rect_contains_pointer(rect) {
        rest + 0.06
    } else {
        rest
    };
    let p = ui.painter();
    p.rect_filled(rect, 8.0, over(c.panel, c.text, k));
    if r.has_focus() {
        let line = Stroke::new(2.0, c.accent[0]);
        p.rect_stroke(rect, 8.0, line, StrokeKind::Inside);
    }
}

/// A picture with its name under it and up to two lines about it, to
/// click. Screen readers call it `told`.
fn card(
    ui: &Ui,
    pictures: &mut Pictures,
    (id, rect): (Id, Rect),
    (of, at): (&Of, u64),
    name: &str,
    lines: &[&str],
    told: &str,
) -> Response {
    let r = ui.interact(rect, id, Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), told));
    if ui.is_rect_visible(rect) {
        let c = colors(ui);
        card_ground(ui, rect, &r, 0.0);
        let side = rect.width() - 12.0;
        let picture = Rect::from_min_size(rect.min + Vec2::splat(6.0), Vec2::splat(side));
        pictures.show(ui, of, at, picture);
        let mut y = picture.bottom() + 3.0;
        let name = [(name, TextStyle::Body, c.text)];
        let rest = lines.iter().map(|l| (*l, TextStyle::Small, c.secondary));
        for (words, style, ink) in name.into_iter().chain(rest) {
            let words = elided(ui, words, &style, ink, side);
            let at = pos2(rect.center().x - words.size().x / 2.0, y);
            y += words.size().y + 1.0;
            ui.painter().galley(at, words, ink);
        }
    }
    r
}

/// A step of Your first cut: its picture, what it is, a line about it and
/// the button for it (what it says, and what screen readers call it).
struct Step<'a> {
    name: &'a str,
    done: bool,
    about: String,
    button: Option<(&'a str, &'a str)>,
}

impl Step<'_> {
    /// Whether its button was pressed.
    fn show(&self, ui: &mut Ui, picture: impl FnOnce(&Ui, Rect)) -> bool {
        ui.horizontal_top(|ui| {
            let (at, _) = ui.allocate_exact_size(Vec2::splat(76.0), Sense::hover());
            picture(ui, at);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().interact_size.y = 18.0;
                    if self.done {
                        let (at, _) = ui.allocate_exact_size(Vec2::splat(BESIDE), Sense::hover());
                        Icon::CHECK_CIRCLE.paint(ui.painter(), at, colors(ui).ok);
                    }
                    let r = ui.label(strong(self.name));
                    if self.done {
                        let told = format!("{}, done", self.name);
                        ui.ctx().accesskit_node_builder(r.id, |n| n.set_value(told));
                    }
                });
                ui.label(small(self.about.as_str(), ui));
                let Some((words, told)) = self.button else {
                    return false;
                };
                let r = ui.button(words);
                ui.ctx()
                    .accesskit_node_builder(r.id, |n| n.set_label(told.to_owned()));
                r.clicked()
            })
            .inner
        })
        .inner
    }
}

impl App {
    /// Opens a sample: a copy to change, with nothing to save until it is.
    fn open_sample(&mut self, s: Sample) {
        self.open_piece(Opening::sample(s.make(self.wood())));
    }

    /// The day the wood in use was tested with the test cut.
    fn tested(&self) -> Option<String> {
        let b = self.profiles.as_ref()?;
        match &b.material(&self.material)?.calibration {
            Calibration::Tested(day) => Some(day.clone()),
            Calibration::Estimated => None,
        }
    }

    pub(super) fn home(&mut self, ui: &mut Ui) {
        self.look_for_projects(ui.ctx());
        let wide = ui.available_width();
        let room = if wide < 900.0 { 14.0 } else { 28.0 };
        let page = (wide - 2.0 * room).clamp(200.0, PAGE);
        let mut at = ui.available_rect_before_wrap();
        at.min += vec2(((wide - page) / 2.0).max(room), 22.0);
        at.set_width(page);
        ui.scope_builder(UiBuilder::new().max_rect(at), |ui| {
            self.home_head(ui);
            if self.first_cut_shows() {
                self.first_cut(ui);
            }
            self.pending_tests(ui);
            self.home_projects(ui);
            self.home_samples(ui);
            self.home_makers(ui);
            ui.add_space(SECTION);
        });
    }

    /// All three steps of Your first cut are done.
    fn first_cut_done(&self) -> bool {
        self.projects.cut == [true; 2] && self.tested().is_some()
    }

    /// Your first cut is there until it's put away, or all of it's done.
    fn first_cut_shows(&self) -> bool {
        !self.shell.first_cut_dismissed && (!self.first_cut_done() || self.projects.asked)
    }

    /// Brings Your first cut back, done or not.
    pub(super) fn show_first_cut(&mut self) {
        self.shell.first_cut_dismissed = false;
        self.projects.asked = self.first_cut_done();
        io::save_shell(&self.shell);
        self.leave_for(Leave::Home);
    }

    /// Reads which projects there are, now and then: they can be saved, or
    /// thrown away, outside this window.
    pub(super) fn look_for_projects(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let p = &mut self.projects;
        let due = p.at.is_none_or(|t| now - t > LOOK);
        if due || p.of.0 != self.export_dir || p.of.1 != self.shell.recent {
            p.of = (self.export_dir.clone(), self.shell.recent.clone());
            p.found = io::list_projects(&p.of.0, &p.of.1);
            p.cut = [FIRST, SAMPLES[0]].map(|s| io::exported(&p.of.0, s.name));
            p.discarded = self
                .recovery
                .as_ref()
                .is_some_and(|r| !r.discarded().is_empty());
            p.at = Some(now);
        }
    }

    /// The name, the two ways to start, and what everything's set to.
    fn home_head(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("LL Studio").text_style(theme::display()));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let keys = |ui: &Ui, about: &str, k| format!("{about} ({})", keys_of(ui.ctx(), &k));
            let new = ui.add(PrimaryWith(Some(Icon::PLUS), "New piece…"));
            let about = "Choose a style, shape, size and layers";
            let about = keys(ui, about, super::document::keys::NEW);
            if new.on_hover_text(about).clicked() {
                self.open_window(Window::NewPiece);
            }
            let open = Button::new((Icon::FOLDER_OPEN.atom(BESIDE), "Open…"));
            let open = ui.add(open.min_size(vec2(72.0, 30.0)));
            let about = "Open a project (.llproj); you can also drop one on the window";
            let about = keys(ui, about, super::document::keys::OPEN);
            if open.on_hover_text(about).clicked() {
                self.open();
            }
        });
        ui.add_space(8.0);
        let laser = self
            .laser()
            .map_or("No laser profile".to_owned(), |m| m.name.clone());
        let wood = self
            .profiles
            .as_ref()
            .and_then(|b| b.material(&self.material))
            .map_or(String::new(), |m| m.name.clone());
        let known = match self.tested() {
            Some(day) => format!("tested {day}"),
            None => "estimated".to_owned(),
        };
        let words = format!(
            "{laser} · {} · {wood} ({known}) · {} sheets",
            ll_export::adapter::name(self.software),
            sheet_words(self.sheet()),
        );
        ui.horizontal_wrapped(|ui| {
            ui.label(small(words, ui));
            let set = Button::new((Icon::GEAR_SIX.atom(14.0), small("Preferences", ui)));
            if ui.add(set.frame_when_inactive(false)).clicked() {
                self.open_window(Window::Preferences);
            }
        });
    }

    /// The test cut, a piece from one sheet, then the mandala.
    fn first_cut(&mut self, ui: &mut Ui) {
        enum Go {
            Away,
            Save,
            Enter,
            Open(Sample),
        }
        let pending = self.shell.pending_tests.iter();
        let pending = pending
            .rev()
            .find(|(id, _)| *id == self.material)
            .map(|(_, day)| day.clone());
        let test = match (self.tested(), pending) {
            (Some(day), _) => Step {
                name: "1. Test cut",
                done: true,
                about: format!("Done {day}: files are cut to size for this wood."),
                button: None,
            },
            (None, Some(day)) => Step {
                name: "1. Test cut",
                done: false,
                about: format!("Saved {day}. Cut it, then measure it."),
                button: Some(("Enter results", "Enter the test cut's results")),
            },
            (None, None) => Step {
                name: "1. Test cut",
                done: false,
                about: "About 8 min: it shows what your laser takes off this wood.".to_owned(),
                button: Some(("Save test file", "Save test file")),
            },
        };
        let saved = test.button.is_some_and(|b| b.0 != "Save test file");
        let small_one = Step {
            name: "2. A small piece",
            done: self.projects.cut[0],
            about: format!("{}, from one 12 × 12 in sheet.", FIRST.about()),
            button: Some(("Open", "Open the small piece")),
        };
        let big = SAMPLES[0];
        let big_one = Step {
            name: "3. The real thing",
            done: self.projects.cut[1],
            about: format!("{}, from seven 12 × 12 in sheets.", big.about()),
            button: Some(("Open", "Open the real thing")),
        };
        let mut go = None;
        ui.add_space(SECTION);
        let c = colors(ui);
        Frame::new()
            .fill(over(c.panel, c.text, 0.04))
            .corner_radius(10)
            .inner_margin(Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Your first cut").text_style(TextStyle::Heading));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let x = IconButton::new(Icon::X, "Put Your first cut away").small();
                        let about = "Put it away (Find a command, Your first cut brings it back)";
                        if ui.add(x).on_hover_text(about).clicked() {
                            go = Some(Go::Away);
                        }
                    });
                });
                ui.add_space(6.0);
                let pictures = &mut self.pictures;
                let mut step = |ui: &mut Ui, k: usize| match k {
                    0 => {
                        let round = |ui: &Ui, at: Rect| {
                            let (c, p) = (colors(ui), ui.painter());
                            let mid = at.center();
                            p.circle_filled(mid, at.width() * 0.44, over(c.panel, c.text, 0.10));
                            let icon = Rect::from_center_size(mid, Vec2::splat(30.0));
                            Icon::RULER.paint(p, icon, c.secondary);
                        };
                        if test.show(ui, round) {
                            go = Some(if saved { Go::Enter } else { Go::Save });
                        }
                    }
                    1 => {
                        let of = Of::Sample(FIRST_PICTURE);
                        if small_one.show(ui, |ui, at| pictures.show(ui, &of, 0, at)) {
                            go = Some(Go::Open(FIRST));
                        }
                    }
                    _ => {
                        let of = Of::Sample(0);
                        if big_one.show(ui, |ui, at| pictures.show(ui, &of, 0, at)) {
                            go = Some(Go::Open(big));
                        }
                    }
                };
                if ui.available_width() >= 740.0 {
                    ui.columns(3, |cols| {
                        for (k, ui) in cols.iter_mut().enumerate() {
                            step(ui, k);
                        }
                    });
                } else {
                    for k in 0..3 {
                        step(ui, k);
                    }
                }
            });
        match go {
            Some(Go::Away) => {
                self.shell.first_cut_dismissed = true;
                self.projects.asked = false;
                io::save_shell(&self.shell);
            }
            Some(Go::Save) => self.save_test_file(),
            Some(Go::Enter) => self.enter_results(),
            Some(Go::Open(s)) => self.open_sample(s),
            None => {}
        }
    }

    /// Writes the test cut, to be entered once it's cut and measured.
    pub(super) fn save_test_file(&mut self) {
        match io::write_test_cut(&self.export_dir) {
            Ok(path) => {
                let entry = (self.material.clone(), io::today());
                if !self.shell.pending_tests.contains(&entry) {
                    self.shell.pending_tests.push(entry);
                    io::save_shell(&self.shell);
                }
                let words = format!(
                    "Wrote the test cut, and what to measure next to it. Cut it in {}, then enter the results here.",
                    ll_export::adapter::name(self.software)
                );
                self.offer(words, Do::Show(path.into()));
            }
            Err(e) => self.fail(e),
        }
    }

    /// The test cuts saved and not entered yet, but for the one that's a
    /// step of Your first cut.
    fn pending_tests(&mut self, ui: &mut Ui) {
        let first = self.first_cut_shows() && self.tested().is_none();
        let (mut enter, mut forget) = (None, None);
        for (k, (id, day)) in self.shell.pending_tests.iter().enumerate() {
            if first && *id == self.material {
                continue;
            }
            let name = self
                .profiles
                .as_ref()
                .and_then(|b| b.material(id))
                .map_or(id.clone(), |m| m.name.clone());
            ui.add_space(if enter.is_none() { 12.0 } else { 6.0 });
            ui.horizontal(|ui| {
                ui.notice(Tone::Info, format!("{name}: test cut saved {day}"));
                if ui.button("Enter results").clicked() {
                    enter = Some(id.clone());
                }
                let x = IconButton::new(Icon::X, "Forget this test cut").small();
                if ui.add(x).on_hover_text("Forget this test cut").clicked() {
                    forget = Some(k);
                }
            });
        }
        if let Some(k) = forget {
            self.shell.pending_tests.remove(k);
            io::save_shell(&self.shell);
        }
        if let Some(id) = enter {
            self.material = id;
            self.send_profiles();
            self.enter_results();
        }
    }

    /// Your projects: a picture of each, newest first.
    fn home_projects(&mut self, ui: &mut Ui) {
        let n = self.projects.found.len();
        let most = across(ui.available_width(), (LEAST, GAP)) * ROWS;
        let more = n > most;
        let shown = if more && !self.projects.all { most } else { n };
        let mut folder = false;
        heading(ui, "Your projects", |ui| {
            if self.projects.discarded
                && ui
                    .button("Recover discarded work…")
                    .on_hover_text("Work closed without saving in the last 7 days")
                    .clicked()
            {
                self.show_discarded();
            }
            if more {
                let words = if self.projects.all {
                    "Show fewer".to_owned()
                } else {
                    format!("Show all {n}")
                };
                if ui.button(words).clicked() {
                    self.projects.all = !self.projects.all;
                }
            }
            // What's left of the line, from its left end.
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let dir = small(self.export_dir.as_str(), ui);
                let b = Button::new((Icon::FOLDER_OPEN.atom(14.0), dir)).truncate();
                let r = ui.add(b.frame_when_inactive(false));
                ui.ctx()
                    .accesskit_node_builder(r.id, |n| n.set_label("Show the LL Studio folder"));
                let about = format!("Show in folder: {}", self.export_dir);
                folder = r.on_hover_text(about).clicked();
            });
        });
        if folder {
            let dir = PathBuf::from(&self.export_dir);
            io::make_folder(&dir);
            if let Err(e) = io::reveal(&dir) {
                self.fail(e);
            }
        }
        if n == 0 {
            ui.weak("What you save shows up here. Start with a new piece, or a sample.");
            return;
        }
        let places = grid(ui, shown, (LEAST, GAP), |_, w| w + WORDS);
        let mut act = None;
        for (f, rect) in self.projects.found.iter().zip(places) {
            let of = Of::File(f.path.clone());
            let when = ago(f.at);
            let about = self.pictures.about(&of).map(str::to_owned);
            let mut lines: Vec<&str> = about.as_deref().into_iter().collect();
            lines.push(&when);
            let id = Id::unique(("project", &f.path));
            let told = format!("{} · {when}", f.name);
            let pictures = &mut self.pictures;
            let r = card(
                ui,
                pictures,
                (id, rect),
                (&of, f.at),
                &f.name,
                &lines,
                &told,
            );
            let elsewhere = f.path.parent() != Some(self.export_dir.as_ref());
            let menu = |ui: &mut Ui| project_menu(ui, elsewhere);
            let by_menu = more_button(ui, (id, rect), &f.name, menu);
            let by_click = Popup::context_menu(&r).show(menu).and_then(|m| m.inner);
            let r = r.on_hover_text(f.path.display().to_string());
            let did = by_menu.or(by_click);
            let did = did.or_else(|| r.clicked().then_some(Act::Open));
            if let Some(what) = did {
                act = Some((what, f.clone()));
            }
        }
        if let Some((what, f)) = act {
            self.act_on(what, &f);
        }
    }

    /// Does `what` to a project that isn't open.
    fn act_on(&mut self, what: Act, f: &Found) {
        match what {
            Act::Open => {
                self.open_file(&f.path);
            }
            Act::Duplicate => match io::duplicate_project(&f.path) {
                Ok(to) => {
                    if self.shell.recent.contains(&f.path.display().to_string()) {
                        self.shell.remember(&to);
                        io::save_shell(&self.shell);
                    }
                    self.projects.changed();
                    self.tell(format!("Copied to {}", io::stem(&to)));
                }
                Err(e) => self.fail(e),
            },
            Act::Rename => self.ask(Asking::Rename {
                of: Some(f.path.clone()),
                name: f.name.clone(),
                why: String::new(),
            }),
            Act::Show => {
                if let Err(e) = io::reveal(&f.path) {
                    self.fail(e);
                }
            }
            Act::TakeOff => {
                self.shell.forget(&f.path);
                io::save_shell(&self.shell);
            }
        }
    }

    /// The samples: a click opens a copy.
    fn home_samples(&mut self, ui: &mut Ui) {
        heading(ui, "Samples", |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.label(small("Pieces to open, change and cut", ui));
            });
        });
        let mut open = None;
        let places = grid(ui, SAMPLES.len(), (LEAST, GAP), |_, w| w + WORDS - 16.0);
        for (k, (s, rect)) in SAMPLES.into_iter().zip(places).enumerate() {
            let id = Id::unique(("sample", k));
            let about = s.about();
            let of = Of::Sample(k);
            let pictures = &mut self.pictures;
            let r = card(
                ui,
                pictures,
                (id, rect),
                (&of, 0),
                s.name,
                &[&about],
                s.name,
            );
            if r.on_hover_text(s.style.about()).clicked() {
                open = Some(s);
            }
        }
        if let Some(s) = open {
            self.open_sample(s);
        }
    }

    /// Everything else: maps, signs, lamps and so on.
    fn home_makers(&mut self, ui: &mut Ui) {
        const PAD: f32 = 12.0;
        const ICON: f32 = 26.0;
        heading(ui, "More to make", |_| {});
        let makers = makers();
        let c = colors(ui);
        let line = ui.text_style_height(&TextStyle::Body);
        let mut about = Vec::new();
        let places = grid(ui, makers.len(), (268.0, GAP), |ui, wide| {
            let font = TextStyle::Small.resolve(ui.style());
            for m in &makers {
                let (words, font) = (m.3.to_owned(), font.clone());
                let room = wide - ICON - 3.0 * PAD;
                about.push(ui.fonts_mut(|f| f.layout(words, font, c.secondary, room)));
            }
            // As tall as the longest of the lines needs.
            let tallest = about.iter().map(|g| g.size().y).fold(0.0, f32::max);
            2.0 * PAD - 2.0 + line + 3.0 + tallest
        });
        let mut go = None;
        for (((to, icon, name, words), about), rect) in makers.into_iter().zip(about).zip(places) {
            let r = ui.interact(rect, Id::unique(("maker", name)), Sense::click());
            r.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), name));
            ui.ctx()
                .accesskit_node_builder(r.id, |n| n.set_description(words));
            if ui.is_rect_visible(rect) {
                card_ground(ui, rect, &r, 0.04);
                let at = rect.min + vec2(PAD, PAD);
                let icon_at = Rect::from_min_size(at, Vec2::splat(ICON));
                icon.paint(ui.painter(), icon_at, c.accent[0]);
                let at = at + vec2(ICON + PAD, -1.0);
                let room = rect.right() - PAD - at.x;
                let name = elided(ui, name, &TextStyle::Body, c.text, room);
                ui.painter().galley(at, name, c.text);
                ui.painter()
                    .galley(at + vec2(0.0, line + 3.0), about, c.secondary);
            }
            if r.clicked() {
                go = Some(to);
            }
        }
        match go {
            Some(Maker::Window(w)) => self.open_window(w),
            Some(Maker::Tool(t)) => self.leave_for(Leave::Tool(t)),
            None => {}
        }
    }
}

/// What can be done with a project; `elsewhere`: it isn't in the LL Studio
/// folder.
fn project_menu(ui: &mut Ui, elsewhere: bool) -> Option<Act> {
    let mut did = None;
    let mut item = |ui: &mut Ui, name: &str, act: Act| {
        if ui.button(name).clicked() {
            did = Some(act);
        }
    };
    item(ui, "Open", Act::Open);
    item(ui, "Duplicate", Act::Duplicate);
    item(ui, "Rename…", Act::Rename);
    item(ui, "Show in folder", Act::Show);
    if elsewhere {
        ui.separator();
        item(ui, "Take off this list", Act::TakeOff);
    }
    did
}

/// The button for a project's menu, over a corner of its card. It shows
/// while the mouse is on the card, and when the keyboard gets there.
fn more_button(
    ui: &mut Ui,
    (card_id, card): (Id, Rect),
    name: &str,
    menu: impl FnOnce(&mut Ui) -> Option<Act>,
) -> Option<Act> {
    let at = Rect::from_min_size(card.right_top() + vec2(-31.0, 7.0), Vec2::splat(24.0));
    let id = card_id.with("more");
    let open = Popup::is_id_open(ui.ctx(), id);
    // Over the card: it takes no room of its own.
    let mut ui = ui.new_child(UiBuilder::new().id_salt(id).max_rect(at));
    let next = ui.next_auto_id();
    let focus = ui.memory(|m| m.has_focus(next));
    if !(open || focus || ui.rect_contains_pointer(card)) {
        ui.set_opacity(0.0);
    }
    let c = colors(&ui);
    ui.painter()
        .rect_filled(at, 6.0, over(c.raised, c.text, 0.06));
    let told = format!("More for {name}");
    let b = ui.add(IconButton::new(Icon::DOTS_THREE, &told).small());
    Popup::menu(&b).id(id).show(menu).and_then(|m| m.inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::cost::Takes;
    use crate::app::testing::{
        Window as Whole, at, bytes, click, new_piece, projects, save_as, small, takes, type_name,
        until, window, window_with,
    };
    use egui_kittest::kittest::Queryable as _;

    fn go_home(h: &mut Whole) {
        h.state_mut().leave_for(Leave::Home);
        h.run_steps(3);
        assert!(h.state().screen == crate::app::Screen::Home);
    }

    fn has(h: &Whole, words: &str) -> bool {
        h.query_by_label(words).is_some()
    }

    /// Finds the command Your first cut and runs it.
    fn ask_for_the_card(h: &mut Whole) {
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
        h.run_steps(2);
        h.event(egui::Event::Text("first cut".to_owned()));
        h.run_steps(2);
        h.key_press(egui::Key::Enter);
        h.run_steps(3);
    }

    /// Chooses `what` from the menu of the project called `of`.
    fn menu(h: &mut Whole, of: &str, what: &str) {
        click(h, &format!("More for {of}"));
        click(h, what);
    }

    #[test]
    fn a_projects_menu_copies_renames_and_takes_off() {
        let mut h = window();
        new_piece(&mut h, "Mine");
        save_as(&mut h, "Mine");
        go_home(&mut h);
        menu(&mut h, "Mine", "Duplicate");
        assert_eq!(projects(&h), ["Mine", "Mine 2"]);
        assert_eq!(bytes(&at(&h, "Mine 2")), bytes(&at(&h, "Mine")));
        menu(&mut h, "Mine 2", "Rename…");
        type_name(&mut h, "Yours");
        h.key_press(egui::Key::Enter);
        h.run_steps(3);
        assert_eq!(projects(&h), ["Mine", "Yours"]);
        assert!(has(&h, "Yours · just now") && !has(&h, "Mine 2 · just now"));
        // The name of another one is not to be had.
        menu(&mut h, "Yours", "Rename…");
        type_name(&mut h, "Mine");
        h.key_press(egui::Key::Enter);
        h.run_steps(3);
        assert_eq!(projects(&h), ["Mine", "Yours"]);
        click(&mut h, "Cancel");
        // A right click opens the same menu; those in the folder can't be
        // taken off the list, being there.
        h.get_by_label("Mine · just now").click_secondary();
        h.run_steps(3);
        assert!(has(&h, "Duplicate") && !has(&h, "Take off this list"));
        click(&mut h, "Open");
        assert_eq!(h.state().title(), "Mine");
        // One from elsewhere can, and its file stays.
        let there = io::project_path(io::default_export_dir().as_ref(), "Far");
        io::save_project(&there, None, &small(), &io::Sources::new()).unwrap();
        assert!(h.state_mut().open_file(&there));
        h.run_steps(3);
        go_home(&mut h);
        assert!(has(&h, "Far · just now"));
        menu(&mut h, "Far", "Take off this list");
        assert!(!has(&h, "Far · just now") && has(&h, "Mine · just now"));
        assert!(io::exists(&there));
    }

    #[test]
    fn older_projects_fold_away_and_new_files_turn_up() {
        let mut h = window();
        assert!(
            h.query_by_label_contains("What you save shows up here")
                .is_some()
        );
        new_piece(&mut h, "Mine");
        save_as(&mut h, "Mine");
        let first = at(&h, "Mine");
        for _ in 1..20 {
            io::duplicate_project(&first).unwrap();
        }
        go_home(&mut h);
        let shown = |h: &Whole| h.query_all_by_label_contains(" · just now").count();
        assert_eq!(shown(&h), 16, "two rows of eight");
        click(&mut h, "Show all 20");
        assert_eq!(shown(&h), 20);
        // One that turns up in the folder turns up here.
        io::duplicate_project(&first).unwrap();
        for _ in 0..200 {
            h.step();
        }
        assert_eq!(shown(&h), 21);
        click(&mut h, "Show fewer");
        assert_eq!(shown(&h), 16);
        assert!(has(&h, "Show all 21"));
    }

    #[test]
    fn the_first_cut_says_whats_next() {
        let mut h = window();
        let id = h.state().material.clone();
        click(&mut h, "Save test file");
        assert_eq!(h.state().shell.pending_tests.len(), 1);
        // What's next is to measure it, and that's said in one place.
        assert!(has(&h, "Enter the test cut's results"));
        assert!(!has(&h, "Save test file") && !has(&h, "Enter results"));
        click(&mut h, "Enter the test cut's results");
        assert_eq!(h.state().windows.top(), Some(Window::Results));
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        // Put away, the test cut to enter is still there on its own.
        click(&mut h, "Put Your first cut away");
        assert!(!has(&h, "Your first cut") && has(&h, "Enter results"));
        ask_for_the_card(&mut h);
        assert!(has(&h, "Your first cut") && !has(&h, "Enter results"));
        // Another wood's is said beside it.
        h.state_mut().shell.pending_tests[0].0 = "walnut-3mm-20w".to_owned();
        h.run_steps(2);
        assert!(has(&h, "Save test file") && has(&h, "Enter results"));
        click(&mut h, "Forget this test cut");
        assert!(!has(&h, "Enter results"));
        // Tested, there's nothing left of the first step to do.
        let woods = &mut h.state_mut().profiles.as_mut().unwrap().materials;
        let wood = woods.iter_mut().find(|m| m.id == id).unwrap();
        wood.calibration = Calibration::Tested("2026-12-01".to_owned());
        h.run_steps(2);
        assert!(!has(&h, "Save test file"));
        assert!(h.query_by_label_contains("Done 2026-12-01").is_some());
        assert!(h.query_by_label_contains("(tested 2026-12-01)").is_some());
        // The two pieces it leads to.
        click(&mut h, "Open the small piece");
        let piece = &h.state().doc.project.piece;
        assert_eq!(
            (h.state().title().as_str(), piece.layers.len()),
            (FIRST.name, 3)
        );
        assert!(!h.state().unsaved(), "a sample is nothing to save");
        // Exported, it's ticked; with the other one too, the card is done.
        click(&mut h, "Export");
        click(&mut h, "Export sheets");
        until(&mut h, "exported", |a| !a.last_export.is_empty());
        go_home(&mut h);
        assert!(has(&h, "2. A small piece, done") && has(&h, "3. The real thing"));
        click(&mut h, "Open the real thing");
        assert_eq!(h.state().title(), SAMPLES[0].name);
        let dir = PathBuf::from(&h.state().export_dir);
        io::make_folder(&dir.join(SAMPLES[0].name));
        go_home(&mut h);
        assert!(!has(&h, "Your first cut") && has(&h, "Your projects"));
        // Asked for, it comes back all the same.
        ask_for_the_card(&mut h);
        assert!(has(&h, "Your first cut") && has(&h, "3. The real thing, done"));
        click(&mut h, "Put Your first cut away");
        assert!(!has(&h, "Your first cut"));
    }

    #[test]
    fn the_first_pieces_take_the_sheets_they_say() {
        for (s, sheets) in [(FIRST, 1), (SAMPLES[0], 7)] {
            let taken = takes(s.style, s.layers, s.mm, 305, 1);
            assert!(
                matches!(taken, Takes::Cut(c) if c.sheets == sheets),
                "{}: {taken:?}",
                s.name
            );
        }
    }

    #[test]
    fn every_sample_is_the_piece_it_says() {
        for (s, doc) in SAMPLES.into_iter().chain([FIRST]).zip(samples()) {
            let piece = &doc.project.piece;
            assert_eq!(doc.project.name, s.name);
            assert_eq!(piece.layers.len(), s.layers as usize, "{}", s.name);
            assert_eq!(piece.outline.size().0, s.mm * 1_000, "{}", s.name);
            assert_eq!(piece.make.backlit, s.backlit, "{}", s.name);
            assert!(given(s.name) && given(&format!("{} 12", s.name)));
        }
        assert!(!given("For Leo") && !given("Lace") && !given("2026"));
    }

    /// Nothing on the page is cut off, however narrow the window.
    #[test]
    fn the_page_fits_a_narrow_window() {
        let mut h = window_with(|app| app.shell.pending_tests = vec![("oak".into(), "x".into())]);
        for wide in [1_440.0, 1_000.0, 800.0, 640.0] {
            h.set_size(vec2(wide, 700.0));
            h.run_steps(4);
            for words in [
                "New piece…",
                "Preferences",
                "Save test file",
                "Open the real thing",
                "Put Your first cut away",
                "Show the LL Studio folder",
                "Doyle bowl",
                "Import layers",
            ] {
                let at = h.get_by_label(words).rect();
                assert!(
                    at.left() >= 0.0 && at.right() <= wide,
                    "{words} at {at}, {wide} wide"
                );
            }
        }
    }
}
