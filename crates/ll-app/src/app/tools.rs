//! Home's tools (UI_DESIGN §3.3): a sign, a star map, a sound wave, an
//! inlay, a lamp shade and a tile panel. Each makes cut files of its own on
//! a page laid out like the editor: its settings on the left, what they make
//! in the middle, in its wood, and what to know about it on the right.
//!
//! A tool only has its settings and says what they make ([`Made`]). The
//! page, the picture and the export are the same for all of them, and it's
//! made again whenever something it depends on changes.

use super::document::{Leave, Want};
use super::keys;
use super::notices::Do;
use super::{App, Screen, View, ground, scrolled, side_panel};
use crate::controls::{BESIDE, Controls, IconButton, Primary, Tone, floating, keys_of};
use crate::icon::Icon;
use crate::theme::{self, colors};
use crate::{dialogs, io};
use eframe::egui;
use egui::{
    Align, Align2, Button, CentralPanel, Label, Layout, Panel, Rect, RichText, Sense, TextEdit,
    TextStyle, Ui, vec2,
};
use ll_core::flatten::flatten;
use ll_core::ops::{Bool, boolean, even_odd};
use ll_engine::pipeline::ProfilesIn;
use ll_export::svg::Op;
use ll_export::svg::write::Document;
use ll_io::exports::Export;
use ll_mesh::Mesh2D;
use std::path::PathBuf;
use std::sync::Arc;

/// One of Home's tools.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tool {
    Sign,
    StarMap,
    SoundWave,
    Inlay,
    Lamp,
    Tiles,
}

impl Tool {
    pub(super) const ALL: [Self; 6] = [
        Self::Sign,
        Self::StarMap,
        Self::SoundWave,
        Self::Inlay,
        Self::Lamp,
        Self::Tiles,
    ];

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Sign => "Name sign",
            Self::StarMap => "Star map",
            Self::SoundWave => "Sound wave",
            Self::Inlay => "Inlay",
            Self::Lamp => "Lamp shade",
            Self::Tiles => "Tile panel",
        }
    }

    pub(super) fn icon(self) -> Icon {
        match self {
            Self::Sign => Icon::TEXT_AA,
            Self::StarMap => Icon::MOON_STARS,
            Self::SoundWave => Icon::WAVEFORM,
            Self::Inlay => Icon::INTERSECT,
            Self::Lamp => Icon::LAMP,
            Self::Tiles => Icon::HEXAGON,
        }
    }

    /// Whether its parts are laid out on sheets; else it's one part.
    fn nests(self) -> bool {
        !matches!(self, Self::StarMap | Self::SoundWave)
    }

    /// What to say when a file dropped on it is none of its own.
    pub(super) fn wants(self) -> &'static str {
        match self {
            Self::Inlay => "The inlay's motif is an SVG drawing (.svg).",
            Self::SoundWave => "A sound wave is made from an M4A, MP3, Opus, AAC or WAV recording.",
            Self::StarMap => "The star map reads the Bright Star Catalogue's file called catalog.",
            Self::Sign | Self::Lamp | Self::Tiles => "This page doesn't need a file.",
        }
    }

    pub(super) fn about(self) -> &'static str {
        match self {
            Self::Sign => "Words on a plate, cut through or engraved, with hang holes",
            Self::StarMap => "The night sky over a place at a moment, its stars as holes",
            Self::SoundWave => "A voice memo or a song as a sound wave, cut in one piece",
            Self::Inlay => {
                "A motif from an SVG inlaid in a board: pockets in one wood, inserts from another"
            }
            Self::Lamp => {
                "A shade bent from slotted panels, with its rings, its bulb's clearance checked"
            }
            Self::Tiles => {
                "Tiles that never repeat, as a panel for the wall or a puzzle to lay by hand"
            }
        }
    }
}

/// Something a tool makes, as it's drawn: parts in their woods, and what's
/// burnt into them. In µm, y down.
#[derive(Clone, Debug, Default)]
pub(super) struct Thing {
    pub(super) name: String,
    pub(super) parts: Vec<(Mesh2D, [f32; 3])>,
    /// Engraved areas, and lines.
    pub(super) dark: Mesh2D,
    pub(super) lines: Vec<Vec<[f32; 2]>>,
    /// Where its middle is, and how large it is.
    pub(super) mid: [f32; 2],
    pub(super) size: [f32; 2],
}

impl Thing {
    /// What's left of `doc`'s sheet once it's cut, in one wood.
    #[expect(clippy::cast_precision_loss, reason = "sizes on a sheet, in µm")]
    pub(super) fn cut(doc: &Document, name: &str, wood: [f32; 3]) -> Self {
        let (mut edges, mut areas, mut lines) = (Vec::new(), Vec::new(), Vec::new());
        for p in &doc.paths {
            for c in &p.contours {
                let mut line = flatten(c, 25);
                match p.op {
                    Op::Cut | Op::Release if c.closed => edges.push(line),
                    Op::Engrave if c.closed => areas.push(line),
                    _ => {
                        if c.closed {
                            line.extend(line.first().copied());
                        }
                        lines.push(line.iter().map(|p| [p.x as f32, p.y as f32]).collect());
                    }
                }
            }
        }
        let shapes = |rings: &[_]| even_odd(rings).unwrap_or_default();
        let left = shapes(&edges);
        // Nothing's engraved where there's no wood.
        let dark = boolean(&shapes(&areas), &left, Bool::Intersect).unwrap_or_default();
        Self {
            name: name.to_owned(),
            parts: vec![(ll_mesh::triangulate(&left), wood)],
            dark: ll_mesh::triangulate(&dark),
            lines,
            ..Self::default()
        }
        .measured()
    }

    /// With its middle and size worked out.
    #[expect(clippy::cast_precision_loss, reason = "sizes on a sheet, in µm")]
    pub(super) fn measured(mut self) -> Self {
        let all = self.parts.iter().flat_map(|(m, _)| &m.vertices);
        let b = all.fold([i32::MAX, i32::MAX, i32::MIN, i32::MIN], |b, v| {
            [
                b[0].min(v[0]),
                b[1].min(v[1]),
                b[2].max(v[0]),
                b[3].max(v[1]),
            ]
        });
        if b[2] > b[0] {
            let [x0, y0, x1, y1] = b.map(|v| v as f32);
            self.mid = [(x0 + x1) / 2.0, (y0 + y1) / 2.0];
            self.size = [x1 - x0, y1 - y0];
        }
        self
    }
}

/// What a tool makes of its settings.
#[derive(Default)]
pub(super) struct Made {
    /// The folder its files go in: another sign, another folder.
    pub(super) title: String,
    /// The cut files, by name.
    pub(super) sheets: Vec<(String, Document)>,
    /// Files beside them that aren't for cutting.
    pub(super) more: Vec<(String, Vec<u8>)>,
    /// Shown side by side.
    pub(super) things: Vec<Thing>,
    /// What to know about it.
    pub(super) notes: Vec<String>,
    /// What stops the export.
    pub(super) wrong: Vec<String>,
    /// The lamp's own views.
    pub(super) lamp: Option<ll_engine::lamp::Made>,
}

/// Why there's nothing to show.
pub(super) enum Not {
    /// Something is still to be chosen.
    Yet(&'static str),
    /// It can't be made.
    Wrong(String),
}

impl From<String> for Not {
    fn from(why: String) -> Self {
        Self::Wrong(why)
    }
}

/// What the page that's open shows.
#[derive(Default)]
pub(super) struct Page {
    /// What it was made from, and what came of it.
    made: Option<(String, Arc<Result<Made, Not>>)>,
    /// How many there have been: the pictures are told by it to change.
    pub(super) number: u64,
}

/// A length typed in mm, in µm.
#[expect(clippy::cast_possible_truncation, reason = "a piece's size in µm")]
pub(super) fn um(mm: f64) -> i32 {
    (mm * 1_000.0).round() as i32
}

/// A line of what the engine says, and what kind of notice it's for.
fn told(line: &str) -> (Option<Tone>, String) {
    for (head, tone) in [("warning: ", Tone::Warning), ("note: ", Tone::Info)] {
        if let Some(rest) = line.strip_prefix(head) {
            let mut c = rest.chars();
            let first = c.next().map(char::to_uppercase);
            return (
                Some(tone),
                first.into_iter().flatten().chain(c).collect::<String>(),
            );
        }
    }
    (None, line.to_owned())
}

/// A file's row: a button with its name that chooses another; where there's
/// no system dialog, a box for its path. True when it's to be chosen.
pub(super) fn file_row(
    ui: &mut Ui,
    (label, hint, about): (&str, &str, &str),
    path: &mut String,
) -> bool {
    ui.row(label, |ui, id| {
        if !dialogs::SYSTEM {
            let e = TextEdit::singleline(path).hint_text(hint);
            ui.field(e).labelled_by(id).on_hover_text(about);
            return false;
        }
        let at = std::path::Path::new(path.trim());
        let name = at.file_name().map(|n| n.to_string_lossy().into_owned());
        let hover = if name.is_some() {
            format!("{}\n{about}", path.trim())
        } else {
            about.to_owned()
        };
        let words = name.unwrap_or_else(|| "Choose a file…".to_owned());
        let b = Button::new((Icon::FOLDER_OPEN.atom(BESIDE), words));
        let size = vec2(ui.available_width(), 0.0);
        let r = ui.add(b.truncate().min_size(size));
        r.labelled_by(id).on_hover_text(hover).clicked()
    })
}

impl App {
    /// Shows a tool's page, its settings as they were left. (Go there with
    /// [`Leave::Tool`], so that the open piece is asked about first.)
    pub(super) fn enter_tool(&mut self, tool: Tool) {
        self.page.made = None;
        self.view = View::Stack;
        self.zoom_fit();
        self.screen = Screen::Tool(tool);
    }

    /// The wood it's cut from, with its kerf and least walls.
    pub(super) fn own_profiles(&self) -> Result<ProfilesIn, String> {
        self.profiles
            .as_ref()
            .and_then(|b| b.material(&self.material))
            .map(|m| ProfilesIn::new(m, self.thickness()))
            .ok_or_else(|| format!("There's no wood called {}.", self.material))
    }

    /// Everything a tool's result depends on, to know when it's another.
    fn tool_key(&self, tool: Tool) -> String {
        let own = match tool {
            Tool::Sign => self.sign.key(),
            Tool::StarMap => self.stars.key(),
            Tool::SoundWave => self.wave.key(),
            Tool::Inlay => self.inlay_key(),
            Tool::Lamp => self.lamp.key(),
            Tool::Tiles => self.tiles.key(),
        };
        let revision = self.profiles_number;
        format!(
            "{tool:?} {own} {} {} {:?} {revision}",
            self.material,
            self.thickness(),
            self.sheet()
        )
    }

    fn make_tool(&self, tool: Tool) -> Result<Made, Not> {
        match tool {
            Tool::Sign => self.make_sign(),
            Tool::StarMap => self.make_star_map(),
            Tool::SoundWave => self.make_wave(),
            Tool::Inlay => self.make_inlay(),
            Tool::Lamp => self.make_lamp(),
            Tool::Tiles => self.make_tiles(),
        }
    }

    /// What the page's settings make now.
    pub(super) fn made(&mut self, tool: Tool) -> Arc<Result<Made, Not>> {
        match tool {
            Tool::StarMap => self.read_stars(),
            Tool::SoundWave => self.read_recording(),
            _ => {}
        }
        let key = self.tool_key(tool);
        if let Some((k, made)) = &self.page.made
            && *k == key
        {
            return Arc::clone(made);
        }
        let made = Arc::new(self.make_tool(tool));
        self.page.number += 1;
        self.page.made = Some((key, Arc::clone(&made)));
        made
    }

    fn tool_settings(&mut self, ui: &mut Ui, tool: Tool) {
        match tool {
            Tool::Sign => self.sign_settings(ui),
            Tool::StarMap => self.star_settings(ui),
            Tool::SoundWave => self.wave_settings(ui),
            Tool::Inlay => self.inlay_settings(ui),
            Tool::Lamp => self.lamp_settings(ui),
            Tool::Tiles => self.tile_settings(ui),
        }
        if tool != Tool::Inlay {
            self.wood_row(ui);
        }
        if tool == Tool::Lamp {
            self.board_rows(ui); // its joints are made to it
        }
        if tool.nests() {
            self.sheet_row(ui);
        }
    }

    pub(super) fn tool_page(&mut self, ui: &mut Ui, tool: Tool) {
        let c = colors(ui);
        Panel::top("tool_top")
            .frame(ground(c.bar, 8, 6))
            .show(ui, |ui| self.tool_bar(ui, tool));
        // The settings first: what they make is worked out from them.
        let beside = ui.available_width() > 1_080.0;
        side_panel(ui, "tool", true).show(ui, |ui| {
            let made = self.made(tool);
            let ready = matches!(&*made, Ok(m) if m.wrong.is_empty());
            Panel::bottom("tool_foot")
                .frame(ground(c.panel, 12, 10))
                .show(ui, |ui| {
                    if tool.nests() {
                        self.bed_notice(ui);
                    }
                    let r = ui.add_enabled(ready, Primary("Export"));
                    let r = r.on_hover_text("Write the cut files to a folder of their own in the LL Studio folder, for your laser software");
                    if r.clicked() {
                        self.export_tool(&made);
                    }
                });
            scrolled(ui, "tool_scroll", |ui| {
                self.tool_settings(ui, tool);
                if !beside {
                    ui.add_space(10.0);
                    notes(ui, &made);
                }
            });
        });
        let made = self.made(tool);
        if beside {
            side_panel(ui, "tool_notes", false).show(ui, |ui| {
                scrolled(ui, "tool_notes_scroll", |ui| notes(ui, &made));
            });
        }
        CentralPanel::no_frame()
            .frame(ground(c.canvas, 0, 0))
            .show(ui, |ui| self.tool_canvas(ui, &made));
    }

    /// The way back, the tool's name, and what every screen has.
    fn tool_bar(&mut self, ui: &mut Ui, tool: Tool) {
        ui.horizontal(|ui| {
            let key = keys_of(ui.ctx(), &keys::CLOSE);
            if ui
                .add(IconButton::new(Icon::HOUSE, "Home"))
                .on_hover_text(format!("Home ({key})"))
                .clicked()
            {
                self.leave_for(Leave::Home);
            }
            ui.add(Label::new(theme::strong(tool.name()).size(16.0)));
            ui.add_space(4.0);
            let right = Layout::right_to_left(Align::Center);
            ui.with_layout(right, |ui| {
                self.app_buttons(ui);
                let left = Layout::left_to_right(Align::Center);
                ui.with_layout(left, |ui| {
                    let words = RichText::new(tool.about()).color(colors(ui).secondary);
                    ui.add(Label::new(words).truncate());
                });
            });
        });
    }

    /// What it makes, to zoom and move like the editor's views.
    fn tool_canvas(&mut self, ui: &mut Ui, made: &Result<Made, Not>) {
        let rect = ui.available_rect_before_wrap();
        self.notices.lie_over(rect);
        let made = match made {
            Ok(m) => m,
            Err(why) => {
                nothing(ui, rect, why);
                return;
            }
        };
        if let Some(l) = &made.lamp {
            self.lamp_canvas(ui, rect, l);
            return;
        }
        let resp = ui.allocate_rect(rect, Sense::click_and_drag());
        self.zoom_pan(ui, &resp);
        self.show_things(ui, rect, &made.things, self.page.number);
        floating(ui, "toolbar", rect, Align2::CENTER_BOTTOM, |ui| {
            self.zoom_buttons(ui);
        });
    }

    fn export_tool(&mut self, made: &Result<Made, Not>) {
        let Ok(made) = made else { return };
        let sizes = made.sheets.iter().map(|(_, d)| (d.width_um, d.height_um));
        if let Some(off) = sizes.into_iter().find_map(|s| self.off_the_bed(s)) {
            self.fail(format!("Not exported. {}", off.words));
            return;
        }
        let mut out = io::export_for(&self.export_dir, &made.title);
        match self.write_tool(&mut out, made) {
            Ok(files) => {
                let what = match files.as_slice() {
                    [one] => io::file_name(one),
                    many => ll_model::words::count(many.len(), "file"),
                };
                let show = files.into_iter().next();
                let show = show.unwrap_or_else(|| out.dir().to_path_buf());
                let found = match out.finish() {
                    Ok(r) => io::export_words(&r),
                    Err(e) => format!(" {e}."),
                };
                self.offer(format!("Exported {what}.{found}"), Do::Show(show));
            }
            // Half an export replaces nothing it didn't get to.
            Err(e) => match out.keep_all() {
                Ok(_) => self.fail(e),
                Err(also) => self.fail(format!("{e} {also}.")),
            },
        }
    }

    /// Writes the files as the laser software wants them: where they are.
    fn write_tool(&self, out: &mut Export, made: &Made) -> Result<Vec<PathBuf>, String> {
        let mut files = Vec::new();
        for (name, doc) in &made.sheets {
            let stem = name.strip_suffix(".svg").unwrap_or(name);
            for (suffix, d) in ll_export::adapter::files(doc, self.software) {
                let file = if suffix.is_empty() {
                    name.clone()
                } else {
                    format!("{stem}_{suffix}.svg")
                };
                io::export_sheet(out, &file, &d)?;
                files.push(out.dir().join(file));
            }
        }
        for (name, bytes) in &made.more {
            files.push(out.write(name, bytes)?);
        }
        Ok(files)
    }

    /// A file dropped on a tool's page: true when it's one it takes.
    pub(super) fn tool_takes(&mut self, tool: Tool, path: &std::path::Path) -> bool {
        const SOUNDS: [&str; 7] = ["m4a", "mp4", "aac", "opus", "ogg", "mp3", "wav"];
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase());
        let ext = ext.as_deref().unwrap_or_default();
        let to = match tool {
            Tool::Inlay if ext == "svg" => &mut self.inlay.path,
            Tool::SoundWave if SOUNDS.contains(&ext) => &mut self.wave.path,
            // The catalogue's file has no ending.
            Tool::StarMap if ext.is_empty() || ext == "txt" || ext == "dat" => &mut self.stars.path,
            _ => return false,
        };
        *to = path.display().to_string();
        true
    }

    /// Asks for a file in the system's dialog.
    pub(super) fn want_file(&mut self, want: Want) {
        self.want = Some(want);
    }
}

/// What to know about what's made.
fn notes(ui: &mut Ui, made: &Result<Made, Not>) {
    let Ok(m) = made else {
        return;
    };
    ui.label(theme::strong("What you'll cut").size(16.0));
    ui.add_space(2.0);
    for e in &m.wrong {
        ui.notice(Tone::Error, e.as_str());
    }
    for line in &m.notes {
        match told(line) {
            (Some(tone), words) => {
                ui.notice(tone, words);
            }
            (None, words) => {
                ui.add(Label::new(words).wrap());
            }
        }
        ui.add_space(2.0);
    }
}

/// Says why there's nothing to show, where it would be.
fn nothing(ui: &mut Ui, rect: Rect, why: &Not) {
    let c = colors(ui);
    ui.painter().rect_filled(rect, 0.0, c.canvas);
    let (icon, ink, words) = match why {
        Not::Yet(w) => (Icon::INFO, c.secondary, *w),
        Not::Wrong(w) => (Icon::WARNING, c.error, w.as_str()),
    };
    let wide = (rect.width() - 48.0).clamp(120.0, 420.0);
    let words = RichText::new(words).color(c.text);
    let at = Rect::from_center_size(rect.center(), vec2(wide, 120.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(at), |ui| {
        ui.vertical_centered(|ui| {
            let (spot, _) = ui.allocate_exact_size(egui::Vec2::splat(32.0), Sense::hover());
            icon.paint(ui.painter(), spot, ink);
            ui.add_space(4.0);
            ui.style_mut().override_text_style = Some(TextStyle::Body);
            ui.add(Label::new(words).wrap());
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use ll_core::geom::{Contour, Point};
    use ll_export::svg::write::PathItem;

    type Page = Harness<'static, App>;

    /// A window of `size` on `tool`'s page, come to from Home.
    fn page(tool: Tool, size: egui::Vec2, theme: &'static str) -> Page {
        let mut h = Harness::builder().with_size(size).build_eframe(move |cc| {
            let mut app = App::new(&cc.egui_ctx);
            app.set_theme(theme);
            app
        });
        h.run_steps(2);
        // It's further down the page than a small window shows.
        h.get_by_label(tool.name()).click_accesskit();
        h.run_steps(3);
        assert_eq!(h.state().screen, Screen::Tool(tool));
        h
    }

    /// Drops the file `tool` is made from on its page, if it needs one.
    fn feed(h: &mut Page, tool: Tool) {
        let (name, bytes) = match tool {
            Tool::Sign | Tool::Lamp | Tool::Tiles => return,
            Tool::Inlay => (
                "heart.svg",
                br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 90"><path d="M50 88 C20 65 0 45 0 25 A25 25 0 0 1 50 20 A25 25 0 0 1 100 25 C100 45 80 65 50 88 Z"/></svg>"#
                    .to_vec(),
            ),
            Tool::SoundWave => ("hello.wav", swell()),
            Tool::StarMap => ("catalog", sky()),
        };
        let dir = format!("{}/in", h.state().export_dir);
        let path = io::write_bytes(&dir, name, &bytes).unwrap();
        assert!(h.state_mut().tool_takes(tool, path.as_ref()));
        h.run_steps(3);
    }

    /// Two seconds that grow loud and die away, as a 16-bit mono WAV.
    fn swell() -> Vec<u8> {
        let (rate, n) = (8_000_u32, 16_000_u32);
        let mut b = b"RIFF".to_vec();
        b.extend((36 + 2 * n).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16_u32.to_le_bytes());
        b.extend(1_u16.to_le_bytes());
        b.extend(1_u16.to_le_bytes());
        b.extend(rate.to_le_bytes());
        b.extend((2 * rate).to_le_bytes());
        b.extend(2_u16.to_le_bytes());
        b.extend(16_u16.to_le_bytes());
        b.extend(b"data");
        b.extend((2 * n).to_le_bytes());
        for i in 0..n {
            let loud = i16::try_from(i.min(n - i)).unwrap();
            let s = if i % 20 < 10 { 3 * loud } else { -3 * loud };
            b.extend(s.to_le_bytes());
        }
        b
    }

    /// A made-up catalogue: 1,800 stars all over the sky, a few of them
    /// bright, laid out like the Bright Star Catalogue's lines.
    fn sky() -> Vec<u8> {
        let mut text = String::new();
        for k in 0..1_800_u32 {
            let (h, m) = (k * 7 % 24, k * 13 % 60);
            let sign = if k % 2 == 0 { '+' } else { '-' };
            let mag = f64::from(k * 37 % 650) / 100.0;
            text.push_str(&format!(
                "{:75}{h:02}{m:02}00.0{sign}{:02}{m:02}00{:12}{mag:5.2}\n",
                "",
                k * 11 % 90,
                ""
            ));
        }
        text.into_bytes()
    }

    #[test]
    fn every_tool_makes_something_shows_it_and_exports_it() {
        for tool in Tool::ALL {
            let mut h = page(tool, vec2(1440.0, 900.0), "dark");
            let needs = matches!(tool, Tool::Inlay | Tool::SoundWave | Tool::StarMap);
            let made = h.state_mut().made(tool);
            assert_eq!(matches!(&*made, Err(Not::Yet(_))), needs, "{tool:?}");
            feed(&mut h, tool);
            let made = h.state_mut().made(tool);
            let m = match &*made {
                Ok(m) => m,
                Err(Not::Yet(w)) => panic!("{tool:?}: {w}"),
                Err(Not::Wrong(w)) => panic!("{tool:?}: {w}"),
            };
            assert!(m.wrong.is_empty() && !m.notes.is_empty(), "{tool:?}");
            assert!(h.query_by_label("What you'll cut").is_some(), "{tool:?}");
            if tool != Tool::Lamp {
                for t in &m.things {
                    let wood: i64 = t.parts.iter().map(|p| p.0.area2()).sum();
                    assert!(wood > 0 && t.size[0] > 1_000.0, "{tool:?}: {}", t.name);
                }
                assert!(!m.things.is_empty());
            }
            // Its files, in a folder of its own.
            h.get_by_label("Export").click();
            h.run_steps(3);
            let app = h.state();
            assert!(app.notices.last().starts_with("Exported"), "{tool:?}");
            let dir = io::export_for(&app.export_dir, &m.title);
            for (name, _) in &m.sheets {
                assert!(io::exists(&dir.dir().join(name)), "{tool:?}: {name}");
            }
            // Its settings are as they were when it's come back to.
            let key = app.tool_key(tool);
            h.get_by_label("Home").click();
            h.run_steps(3);
            assert_eq!(h.state().screen, Screen::Home);
            h.get_by_label(tool.name()).click();
            h.run_steps(3);
            assert_eq!(h.state().tool_key(tool), key);
        }
    }

    /// With the smallest window the notes go under the settings, and every
    /// button stays in reach.
    #[test]
    fn a_page_fits_the_smallest_window_in_both_themes() {
        for (tool, theme) in Tool::ALL
            .into_iter()
            .zip(["dark", "light"].into_iter().cycle())
        {
            let size = vec2(800.0, 500.0);
            let mut h = page(tool, size, theme);
            feed(&mut h, tool);
            let all = Rect::from_min_size(egui::Pos2::ZERO, size);
            for name in ["Home", "Export", "Preferences", "Find a command"] {
                let at = h.get_by_label(name).rect();
                assert!(all.contains_rect(at), "{tool:?}: {name} is at {at:?}");
            }
            assert!(h.query_by_label("What you'll cut").is_some(), "{tool:?}");
        }
    }

    fn square(at: i32, r: i32) -> Contour {
        let p = |x, y| Point::new(at + x, at + y);
        Contour::polygon(&[p(-r, -r), p(r, -r), p(r, r), p(-r, r)]).unwrap()
    }

    #[test]
    fn a_thing_is_what_is_left_when_its_sheet_is_cut() {
        let doc = Document {
            width_um: 100_000,
            height_um: 100_000,
            paths: vec![
                PathItem {
                    op: Op::Engrave,
                    contours: vec![square(30_000, 2_000)],
                },
                PathItem {
                    op: Op::Cut,
                    contours: vec![square(50_000, 10_000)],
                },
                PathItem {
                    op: Op::Release,
                    contours: vec![square(50_000, 40_000)],
                },
            ],
        };
        let t = Thing::cut(&doc, "Plate", [0.5; 3]);
        // Twice the area, µm²: the plate without its hole.
        let want = 2 * (80_000_i64 * 80_000 - 20_000 * 20_000);
        assert_eq!(t.parts[0].0.area2(), want);
        assert_eq!(t.dark.area2(), 2 * 4_000 * 4_000);
        assert!((t.mid[0] - 50_000.0).abs() < 1.0 && (t.size[1] - 80_000.0).abs() < 1.0);
    }

    #[test]
    fn warnings_and_notes_are_told_apart_from_the_rest() {
        let (tone, words) = told("warning: 30 mm is too small");
        assert_eq!(
            (tone, words.as_str()),
            (Some(Tone::Warning), "30 mm is too small")
        );
        let (tone, words) = told("note: every hole is round");
        assert_eq!(
            (tone, words.as_str()),
            (Some(Tone::Info), "Every hole is round")
        );
        assert_eq!(told("3 panels.").0, None);
    }
}
