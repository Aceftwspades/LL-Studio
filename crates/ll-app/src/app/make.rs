//! The Make panel (UI_DESIGN §4.5): what's added to build the piece: marks,
//! a frame, what holds the layers, lights and printed parts.
//!
//! A change here goes into the piece as one edit, after the options' rules
//! ([`normalise`]) and the fits measured for the printer ([`App::settle`]).

use super::App;
use crate::controls::{Controls, IconButton, Tone};
use crate::icon::Icon;
use crate::io;
use crate::theme;
use eframe::egui;
use egui::{Button, ComboBox, TextEdit, Ui, vec2};
use ll_engine::coupons::Coupon;
use ll_engine::frame_print::frame_depth;
use ll_export::svg::write::mm;
use ll_model::edit::Edit;
use ll_model::led::{Ring, STRIPS, Strip};
use ll_model::project::{Assembly, MakeOptions, Piece, PrintedLayer};
use ll_model::units::Um;
use std::sync::Arc;

/// The options' rules: options that need another one, the printer, a spaced
/// or glued stack, or room, are cleared without it.
fn normalise(
    m: &mut MakeOptions,
    piece: &Piece,
    (thickness, sheet): (i32, (i32, i32)),
    printer: bool,
) {
    let glued = piece.assembly == Assembly::Glued;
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
    if m.printed_frame && !back_screws_on(piece, thickness, sheet) {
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

/// Whether a printed frame is deep enough for its back's screws, and the
/// panel fits the `sheet`.
fn back_screws_on(piece: &Piece, thickness: i32, sheet: (i32, i32)) -> bool {
    frame_depth(piece, thickness) >= ll_print::frame::INSERT_MIN_DEPTH
        && ll_engine::export::back_fits(piece, sheet)
}

/// The frame round the piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Frame {
    None,
    Rings,
    Printed,
}

/// A strip in a few words: its chip, LEDs a metre and sealing.
fn strip_words(st: &Strip) -> String {
    let line = st.name.split([',', '(']).next().unwrap_or(st.name).trim();
    let line = line.trim_start_matches("BTF-LIGHTING ");
    let chip = line.split(" addressable").next().unwrap_or(line);
    let mut out = chip.to_owned();
    // Where the LEDs can't be told apart, how many there are says little.
    if st.per_metre > 0 && !st.name.contains("no dots") {
        out.push_str(&format!(", {}/m", st.per_metre));
    } else {
        out.push_str(&format!(", {} mm", mm(st.width)));
    }
    if let Some(at) = st.name.find("IP")
        && let Some(ip) = st.name.get(at..at + 4)
    {
        out.push_str(&format!(", {ip}"));
    }
    out
}

/// A ring's strip in a few words.
fn ring_words(r: &Ring) -> String {
    match r.width_um {
        Some(w) => format!("A strip {} mm wide", mm(w)),
        None => r
            .strip()
            .map_or_else(|| r.strip.clone(), |s| strip_words(&s)),
    }
}

/// The strips `on_offer` in a list, by their line; the one picked.
fn strip_list(
    ui: &mut Ui,
    now: Option<&str>,
    on_offer: impl Fn(&Strip) -> bool,
) -> Option<&'static Strip> {
    let mut to = None;
    let mut last = "";
    for st in STRIPS.iter().filter(|s| on_offer(s)) {
        let (line, rest) = st.name.split_once(", ").unwrap_or((st.name, ""));
        if line != last {
            ui.add_space(4.0);
            ui.label(theme::small(line, ui));
            last = line;
        }
        let r = ui.selectable_label(now == Some(st.id), rest);
        if r.on_hover_text(st.note).clicked() {
            to = Some(st);
        }
    }
    to
}

/// A pick of a strip for a ring of its own, or none.
fn ring_row(ui: &mut Ui, label: &str, ring: &mut Option<Ring>, about: &str) {
    ui.row(label, |ui, id| {
        let shown = ring.as_ref().map_or_else(|| "None".to_owned(), ring_words);
        let now = ring.as_ref().map(|r| r.strip.clone());
        let mut to = None;
        let r = ui.pick(ComboBox::from_id_salt(label).selected_text(shown), |ui| {
            if ui.selectable_label(now.is_none(), "None").clicked() {
                to = Some(None);
            }
            if let Some(st) = strip_list(ui, now.as_deref(), |_| true) {
                to = Some(Some(st));
            }
        });
        r.response.labelled_by(id).on_hover_text(about);
        if let Some(st) = to {
            *ring = st.map(|st| Ring {
                gap: 0,
                strip: st.id.to_owned(),
                width_um: None,
            });
        }
    });
}

impl App {
    /// Whether there's a 3D printer (without one, printed parts aren't
    /// offered).
    pub(super) fn has_printer(&self) -> bool {
        self.shell.printer.as_deref() != Some("none")
    }

    /// Applies the options' rules to `m` for `piece`, and the fits measured
    /// for the printer (Preferences), so the exports and the 3D view use
    /// them.
    pub(super) fn settle(&self, m: &mut MakeOptions, piece: &Piece) {
        let s = &self.shell;
        if m.combs && s.comb_fit_um.is_some() {
            m.comb_fit_um = s.comb_fit_um;
        }
        if m.printed_diffuser && s.diffuser_um.is_some() {
            m.diffuser_um = s.diffuser_um;
        }
        if m.printed_frame && s.frame_joint_um.is_some() {
            m.frame_joint_um = s.frame_joint_um;
        }
        if m.printed_frame && m.frame_back && s.insert_hole_um.is_some() {
            m.insert_hole_um = s.insert_hole_um;
        }
        let board = (self.thickness(), self.sheet());
        normalise(m, piece, board, self.has_printer());
    }

    /// A length of its own, or `default` while it isn't set: dragging sets
    /// it, and the arrow goes back. `print` is the test print to read it off.
    fn own_mm(
        &mut self,
        ui: &mut Ui,
        (label, about): (&str, &str),
        value: &mut Option<i32>,
        (range, default): (core::ops::RangeInclusive<i32>, i32),
        print: Option<Coupon>,
    ) {
        let own = value.is_some();
        let now = value.unwrap_or(default);
        ui.row(label, |ui, id| {
            let buttons = f32::from(u8::from(own) + u8::from(print.is_some()));
            let side = buttons * (26.0 + ui.spacing().item_spacing.x);
            ui.spacing_mut().interact_size.x = ui.available_width() - side;
            if let Some(um) = self.mm_box(ui, id, about, now, range) {
                *value = Some(um);
            }
            if own
                && ui
                    .add(IconButton::new(Icon::ARROW_COUNTER_CLOCKWISE, "Automatic"))
                    .on_hover_text(format!("Back to its own: {} mm", mm(default)))
                    .clicked()
            {
                *value = None;
            }
            if let Some(print) = print {
                self.test_print_button(ui, label, print);
            }
        });
        if let Some(print) = print {
            self.test_print_steps(ui, print);
        }
    }

    /// The Make workspace's panel.
    pub(super) fn make_panel(&mut self, ui: &mut Ui) {
        let piece = &Arc::clone(&self.doc.project.piece);
        let stacked = piece.layers.len() > 1;
        let printer = self.has_printer();
        let mut m = piece.make.clone();
        let mut gaps = None;
        if stacked {
            ui.section("Marks and tabs", true, |ui| {
                ui.check(&mut m.labels, "Layer numbers").on_hover_text(
                    "Scored at the bottom of each rim, except the front (1 = back)",
                );
                ui.check(&mut m.tabs, "Micro-tabs").on_hover_text(
                    "Each layer behind the front stays in its sheet by 4 small uncut tabs until you cut it free",
                );
            });
            ui.section("Frame and hanging", true, |ui| {
                self.frame_rows(ui, &mut m, piece, printer);
            });
            ui.section("Holding the layers", true, |ui| {
                holding_rows(ui, &mut m, piece, printer);
            });
        }
        if stacked || m.backlit {
            ui.section("Lights", m.backlit || !m.led_rings.is_empty(), |ui| {
                gaps = self.light_rows(ui, &mut m, piece, printer);
            });
        }
        if printer {
            ui.section("Printed parts", false, |ui| {
                self.printed_rows(ui, &mut m, piece);
            });
        }
        if !stacked && !m.backlit {
            ui.label(theme::small(
                "A piece of one layer needs nothing more: it's cut as it is.",
                ui,
            ));
        }
        let edited = m != piece.make;
        if edited {
            self.settle(&mut m, piece);
        }
        let gaps = gaps.map(|g: Vec<i32>| {
            let mut list: Vec<Um> = g.into_iter().map(super::um).collect();
            if list.iter().all(|u| u.get() == 0) {
                list.clear();
            }
            Edit::SetGaps(list)
        });
        let make = (m != piece.make).then(|| Edit::SetMake(Box::new(m)));
        match (gaps, make) {
            (Some(g), Some(m)) if self.gesture.is_none() => self.in_one_step([g, m]),
            (g, m) => {
                for e in g.into_iter().chain(m) {
                    self.send_edit(e);
                }
            }
        }
    }

    /// The frame round the piece, its back and what it hangs by.
    fn frame_rows(&mut self, ui: &mut Ui, m: &mut MakeOptions, piece: &Piece, printer: bool) {
        let mut frame = match (m.frame, m.printed_frame) {
            (true, _) => Frame::Rings,
            (_, true) => Frame::Printed,
            _ => Frame::None,
        };
        let all = [
            (
                Frame::None,
                None,
                "None",
                "No frame: it hangs by the hole in its back layer",
            ),
            (
                Frame::Rings,
                None,
                "Cut",
                "A frame that stays on the piece, cut with it: an 8 mm ring round every layer, plain rings to the stack's depth and a lip over the front, glued in a stack. Needs room for the ring on the sheet",
            ),
            (
                Frame::Printed,
                None,
                "Printed",
                "The frame 3D printed, lip and walls: in one piece up to 229 mm (frame.3mf); a bigger round or rectangular one in pieces that join with half-laps and filament pins. With edge combs, the combs stand in notches in its walls and the lip holds the front layer, so nothing needs glue",
            ),
        ];
        // The light behind a backlit piece takes the printed frame's place.
        let offered = if printer && !m.backlit { 3 } else { 2 };
        ui.row("Frame", |ui, _| ui.choose(&mut frame, &all[..offered]));
        m.frame = frame == Frame::Rings;
        m.printed_frame = frame == Frame::Printed;
        if m.printed_frame {
            let now = ll_engine::frame_print::wall(piece);
            let about = "How thick its walls are: thicker is stiffer, and wider round the piece";
            if let Some(um) = self.mm_row(ui, ("Frame wall", about), now, 6_000..=20_000) {
                m.frame_wall_um = (um != ll_print::frame::WALL).then_some(um);
            }
            let mut on = m.frame_chamfer_um.is_some();
            let r = ui.check(&mut on, "Chamfered front edge").on_hover_text(
                "Bevels the frame's front outer edge at 45°: it prints face down without supports, and the first layer's squash doesn't show",
            );
            if r.changed() {
                m.frame_chamfer_um = on.then_some(1_000);
            }
            if let Some(now) = m.frame_chamfer_um {
                let about = "How far the bevel goes in, and up, from the edge";
                if let Some(um) = self.mm_row(ui, ("Chamfer", about), now, 400..=3_000) {
                    m.frame_chamfer_um = Some(um);
                }
            }
        }
        if frame == Frame::None {
            return;
        }
        let fits = m.frame || back_screws_on(piece, self.thickness(), self.sheet());
        ui.add_enabled_ui(fits, |ui| {
            let about = if m.frame {
                "A back panel glued to the frame's back ring, with a doubled keyhole plate on it to hang the piece by".to_owned()
            } else {
                "A back panel, cut on the laser and screwed to the printed frame's back edge (M3 screws into heat-set inserts in its walls), so the stack stays in without glue; with a doubled keyhole plate on it to hang the piece by".to_owned()
            };
            ui.check(&mut m.frame_back, "Back panel and hanger")
                .on_hover_text(about)
                .on_disabled_hover_text(format!(
                    "The screws need a stack at least {} mm deep, and the panel (the frame's outer edge) has to fit the sheet",
                    mm(ll_print::frame::INSERT_MIN_DEPTH)
                ));
        });
        if m.frame_back && printer {
            ui.check(&mut m.printed_keyhole, "Printed keyhole insert").on_hover_text(
                "One printed PETG insert instead of the two plates cut on the laser (keyhole.3mf). Glue it on with epoxy or CA",
            );
        }
    }

    /// What lights the piece: behind it, round it and between its layers.
    /// The gaps' depths, if they changed (0: the assembly's own).
    fn light_rows(
        &mut self,
        ui: &mut Ui,
        m: &mut MakeOptions,
        piece: &Piece,
        printer: bool,
    ) -> Option<Vec<i32>> {
        if m.backlit {
            self.backlight_rows(ui, m, piece, printer);
        }
        if m.printed_frame {
            let had = m.front_ring.is_some();
            ring_row(
                ui,
                "Front wash",
                &mut m.front_wash,
                "A strip in a bay in front of the front layer, under the printed frame's lip, facing in, so its light washes across the front. The lip widens to hide a tall strip, and the front layer stands off it on 6 pads, or on the combs' long front fingers",
            );
            ring_row(
                ui,
                "Forward ring",
                &mut m.front_ring,
                "A glowing border: a strip lies flat in a channel in the printed frame's walls, facing forward through a white band you print (ring_band.3mf), flush in the frame's face. The walls widen for it (16 mm for a 10 mm strip, more with combs). For a frame printed in one piece; it takes the front wash's place",
            );
            // Both light the front: the one just picked wins.
            if m.front_ring.is_some() && !had {
                m.front_wash = None;
            } else if m.front_wash.is_some() {
                m.front_ring = None;
            }
            if m.front_ring.is_some() {
                let strip = m.front_ring.as_ref().and_then(Ring::strip);
                self.own_mm(
                    ui,
                    (
                        "Ring standoff",
                        "How far its LEDs sit behind the white band. The frame deepens with it. A test print shows what looks even with your strip",
                    ),
                    &mut m.ring_standoff_um,
                    (
                        ll_model::project::RING_STANDOFF_RANGE,
                        ll_engine::front_ring::standoff(piece),
                    ),
                    Some(Self::distance_print(strip.map(|s| s.id))),
                );
            }
            ring_row(
                ui,
                "Edge-lit back",
                &mut m.back_wash,
                "A strip in a bay behind the back layer, on the printed frame's walls, facing in: paint the back panel's inside white, and it glows back through the piece. The frame gets deeper by the bay",
            );
        }
        let gaps = match piece.assembly {
            Assembly::Spaced { gap } if piece.layers.len() > 1 => {
                self.gap_rows(ui, m, piece, gap.get())
            }
            _ => None,
        };
        let lit = !m.led_rings.is_empty()
            || m.front_wash.is_some()
            || m.front_ring.is_some()
            || m.back_wash.is_some()
            || m.backlight_strip.is_some();
        if lit {
            let now = m.led_controller();
            ui.row("WLED board", |ui, id| {
                let combo = ComboBox::from_id_salt("wled_board").selected_text(now.name);
                let r = ui.pick(combo, |ui| {
                    for c in ll_model::led::CONTROLLERS {
                        let r = ui.selectable_label(now.id == c.id, c.name).on_hover_text(format!(
                            "WLED 0.15: {} LED outputs, {} segments",
                            c.outputs, c.segments
                        ));
                        if r.clicked() {
                            let first = c.id == ll_model::led::CONTROLLERS[0].id;
                            m.led_controller = (!first).then(|| c.id.to_owned());
                        }
                    }
                });
                r.response.labelled_by(id).on_hover_text(
                    "The board WLED runs on. Export writes wled/: its settings, presets, depth map and a wled-effects-studio project, checked against this board's outputs and segments",
                );
            });
        }
        gaps
    }

    /// The light behind a backlit piece.
    fn backlight_rows(&mut self, ui: &mut Ui, m: &mut MakeOptions, piece: &Piece, printer: bool) {
        if printer {
            let t = self.shell.diffuser_um;
            let t = mm(t.unwrap_or(ll_print::diffuser::THICKNESS));
            ui.check(&mut m.printed_diffuser, "Printed diffuser").on_hover_text(format!(
                "Print the diffuser in white PLA ({t} mm, solid; a test print in Preferences finds the best for your printer) instead of buying opal acrylic, where it fits the printer's bed (diffuser.3mf)"
            ));
        }
        ui.row("Light board", |ui, id| {
            let own = m.backlight_strip.as_deref();
            let shown = own.map_or_else(
                || "None".to_owned(),
                |s| ll_model::led::strip(s).map_or_else(|| s.to_owned(), |s| strip_words(&s)),
            );
            let mut to = None;
            let combo = ComboBox::from_id_salt("backlight").selected_text(shown);
            let r = ui.pick(combo, |ui| {
                if ui.selectable_label(own.is_none(), "None").clicked() {
                    to = Some(None);
                }
                if let Some(st) = strip_list(ui, own, |s| s.per_metre > 0) {
                    to = Some(Some(st.id.to_owned()));
                }
            });
            r.response.labelled_by(id).on_hover_text(
                "A board behind the diffuser, cut to the piece's shape, with runs of this strip scored on it one LED pitch apart (light_board.svg)",
            );
            if let Some(to) = to {
                m.backlight_strip = to;
            }
        });
        if m.backlight_strip.is_some() {
            ui.check(&mut m.baffles, "Pixel baffles").on_hover_text(
                "An egg-crate of slats between the LEDs, up to the diffuser, so each lights its own square: crisp pixels instead of an even glow (baffles_1.svg…). Paint them black",
            );
            self.own_mm(
                ui,
                (
                    "Board distance",
                    "The board's distance behind the diffuser: 1.5 times the LED pitch unless you set it. A test print shows what looks even with your strip",
                ),
                &mut m.backlight_distance_um,
                (
                    ll_model::project::BACKLIGHT_DISTANCE_RANGE,
                    ll_engine::backlight::of(piece).map_or(25_000, |b| b.distance),
                ),
                printer.then(|| Self::distance_print(m.backlight_strip.as_deref())),
            );
        }
    }

    /// Each gap between two layers: its depth, and the LEDs in it. The
    /// depths when one changed.
    fn gap_rows(
        &mut self,
        ui: &mut Ui,
        m: &mut MakeOptions,
        piece: &Piece,
        own: i32,
    ) -> Option<Vec<i32>> {
        ui.add_space(4.0);
        ui.label(theme::strong("Gaps and LED rings")).on_hover_text(
            "Each gap between two layers, the front's at the top: its own depth, and a ring of LEDs in it if you like, a strip stuck on its edge round the inside of the frame or the combs, facing in. Picking a strip makes its gap deep enough. Strips' widths vary: measure yours",
        );
        let clearance = m.led_clearance();
        let mut gaps = piece.gap_list();
        let mut changed = false;
        for (k, depth) in gaps.iter_mut().enumerate().rev() {
            let gap = u32::try_from(k).unwrap_or(0);
            let ring = m.led_rings.iter().find(|r| r.gap == gap).cloned();
            ui.horizontal(|ui| {
                let size = vec2(34.0, ui.spacing().interact_size.y);
                let id = ui
                    .add_sized(size, egui::Label::new(format!("{}–{}", k + 1, k + 2)))
                    .id;
                ui.spacing_mut().interact_size.x = 84.0;
                if let Some(um) = self.mm_box(ui, id, "This gap's depth", *depth, 1_000..=100_000) {
                    *depth = um;
                    changed = true;
                }
                let words = ring
                    .as_ref()
                    .map_or_else(|| "No LEDs".to_owned(), ring_words);
                ui.spacing_mut().combo_width = ui.available_width();
                let combo = ComboBox::from_id_salt(("led_ring", k)).selected_text(words);
                let now = ring.as_ref().map(|r| r.strip.as_str());
                let mut to = None;
                let r = ui.pick(combo, |ui| {
                    if ui.selectable_label(now.is_none(), "No LEDs").clicked() {
                        to = Some(None);
                    }
                    if let Some(st) = strip_list(ui, now, |_| true) {
                        to = Some(Some((st.id.to_owned(), None)));
                    }
                    ui.add_space(4.0);
                    let custom = ring.as_ref().is_some_and(|r| r.width_um.is_some());
                    let r = ui.selectable_label(custom, "Another strip, by its width");
                    if r.clicked() && !custom {
                        to = Some(Some(("custom".to_owned(), Some(10_000))));
                    }
                });
                r.response.labelled_by(id).on_hover_text(format!(
                    "The LEDs between layers {} and {}",
                    k + 1,
                    k + 2
                ));
                if let Some(to) = to {
                    m.led_rings.retain(|r| r.gap != gap);
                    if let Some((strip, width_um)) = to {
                        m.led_rings.push(Ring {
                            gap,
                            strip,
                            width_um,
                        });
                        m.led_rings.sort_by_key(|r| r.gap);
                    }
                }
            });
            // A strip given by its width.
            if let Some(r) = m.led_rings.iter_mut().find(|r| r.gap == gap)
                && let Some(now) = r.width_um
            {
                let about = "The strip's own width";
                let range = ll_model::led::WIDTH_RANGE;
                if let Some(um) = self.mm_row(ui, ("Strip width", about), now, range) {
                    r.width_um = Some(um);
                }
            }
            // A strip that was just put there, or grew, makes room.
            let now = m.led_rings.iter().find(|r| r.gap == gap);
            if let Some(st) = now.and_then(Ring::strip)
                && *depth < st.gap_with(clearance)
            {
                let need = st.gap_with(clearance);
                if now == ring.as_ref() {
                    ui.notice(
                        Tone::Warning,
                        format!("Too shallow for its strip: {} mm", mm(need)),
                    );
                } else {
                    *depth = need;
                    changed = true;
                }
            }
        }
        if !m.led_rings.is_empty() {
            let about = "Room left either side of a strip in its gap";
            let range = ll_model::led::CLEARANCE_RANGE;
            if let Some(um) = self.mm_row(ui, ("LED clearance", about), clearance, range) {
                m.led_clearance_um = Some(um);
            }
            if m.printed_frame {
                ui.check(&mut m.ring_grooves, "Ring grooves").on_hover_text(
                    "A groove round the printed frame's wall at each ring: the strip presses in, flush with the wall, and stays put without tape",
                );
            }
        }
        changed.then(|| gaps.iter().map(|&g| if g == own { 0 } else { g }).collect())
    }

    /// What the printer makes, and in what.
    fn printed_rows(&mut self, ui: &mut Ui, m: &mut MakeOptions, piece: &Piece) {
        let parts = m.combs || m.printed_frame || m.printed_jig;
        if parts {
            let now = ll_engine::filament::structural(piece).name.to_string();
            let text = self.print_filament.get_or_insert_with(|| now.clone());
            let id = ui.label("Filament").id;
            ui.horizontal(|ui| {
                let wide = ui.available_width() - 52.0;
                let e = TextEdit::singleline(text)
                    .desired_width(wide)
                    .hint_text("PLA Basic Jade White");
                ui.field(e).labelled_by(id).on_hover_text(
                    "What the combs, the printed frame and the jig corners print in: Bambu PLA Basic Black, Bambu PLA Basic Jade White, Bambu PETG HF Black, or any colour in your Bambu Studio's catalogue by its name (PLA Matte Ash Gray). The bill of materials, estimates, steps and 3MF follow it",
                );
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
                ui.label(theme::small(&self.print_filament_result, ui));
            }
        }
        // Layers printed instead of cut, and the whole piece as one print.
        if piece.layers.len() > 1 && ll_engine::relief::fits(piece) {
            ui.row("Print layers", |ui, _| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.spacing_mut().button_padding.x = 8.0;
                for i in 0..piece.layers.len() {
                    let on = m.printed(i).is_some();
                    let r = ui.add(Button::selectable(on, (i + 1).to_string())).on_hover_text(format!(
                        "Print layer {} as a plate as thick as the wood instead of cutting it (L{}_plate.3mf)",
                        i + 1,
                        i + 1
                    ));
                    if !r.clicked() {
                        continue;
                    }
                    m.printed_layers
                        .retain(|l| usize::try_from(l.layer).is_ok_and(|k| k != i));
                    if !on {
                        let white = &ll_print::printer::PLA_BASIC_JADE_WHITE;
                        let own = m.print_filament.clone();
                        m.printed_layers.push(PrintedLayer {
                            layer: u32::try_from(i).unwrap_or(0),
                            filament: own.unwrap_or_else(|| ll_engine::filament::record(white)),
                        });
                    }
                }
            });
            ui.check(&mut m.relief, "Colour relief").on_hover_text(
                "Export also writes relief.3mf: the whole piece as one print, face up, a band of colour per layer (one filament change each, nothing overhangs). Give each band its filament in the slicer",
            );
        } else if !parts {
            ui.label(theme::small(
                "Nothing printed: pick a printed frame, combs or jig above.",
                ui,
            ));
        }
    }
}

/// What holds the layers together.
fn holding_rows(ui: &mut Ui, m: &mut MakeOptions, piece: &Piece, printer: bool) {
    if piece.assembly != Assembly::Glued {
        if !printer {
            ui.label(theme::small(
                "Spacer stacks, cut with the layers and glued between them.",
                ui,
            ));
            return;
        }
        let was = m.combs;
        ui.row("Hold with", |ui, _| {
            ui.choose(
                &mut m.combs,
                &[
                    (false, None, "Spacers", "Small stacks of discs, cut with the layers and glued between them"),
                    (
                        true,
                        None,
                        "Combs",
                        "Four 3D printed combs hold the layers by their rims, each slot fitted to its layer (combs.3mf). With the printed frame they lock into notches in its walls; the cut frame goes where they'd stand",
                    ),
                ],
            )
        });
        if m.combs && !was {
            m.frame = false;
        }
        if m.combs {
            ui.check(&mut m.comb_ribs, "Crush ribs in the comb slots").on_hover_text(
                "Each slot 0.3 mm wider with a rib on each wall that crushes as the layer goes in: for ply that varies, or when you haven't measured each sheet",
            );
        }
        return;
    }
    ui.check(&mut m.pins, "Registration pins").on_hover_text(
        "2 holes for 3 mm dowel in every layer behind the front; they only fit one way round",
    );
    ui.check(&mut m.glue_map, "Glue zones and map")
        .on_hover_text("Engraves where the glue goes, and draws a glue map on the assembly sheet");
    ui.check(&mut m.fence, "Outline fence").on_hover_text(
        "An 8 mm ring cut round each layer behind the front: stack the rings on a board to hold the outline while gluing. A round piece too big for a whole ring on the sheet gets it in arcs, glued in courses like brickwork",
    );
    if m.fence && printer {
        ui.check(&mut m.printed_jig, "Printed jig corners").on_hover_text(
            "Where the piece is too big for a whole ring and isn't round: print 2 corners as tall as the courses instead of cutting a pair per layer (jig.3mf)",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strip_is_told_in_a_few_words() {
        let words = |id| strip_words(&ll_model::led::strip(id).unwrap());
        assert_eq!(words("btf-ws2812b-eco-60-ip30"), "WS2812B ECO, 60/m, IP30");
        assert_eq!(words("ws2812b-60"), "WS2812B, 60/m");
        assert_eq!(words("cob-8mm"), "COB single colour, 8 mm");
        for s in STRIPS {
            let w = strip_words(s);
            assert!((6..40).contains(&w.len()) && !w.contains("BTF"), "{w}");
        }
    }

    /// Rules hold whatever was chosen, and applying them twice changes
    /// nothing more.
    #[test]
    fn options_without_what_they_need_are_cleared() {
        let wood = ll_gen::recipe::Wood::PLY;
        let mut piece = ll_gen::recipe::mandala_piece(5, 200_000, 6_000, wood);
        let every = MakeOptions {
            frame: true,
            printed_frame: true,
            frame_back: true,
            printed_keyhole: true,
            combs: true,
            comb_ribs: true,
            fence: true,
            printed_jig: true,
            printed_diffuser: true,
            baffles: true,
            relief: true,
            ring_grooves: true,
            frame_wall_um: Some(9_000),
            backlight_strip: Some("ws2812b-60".to_owned()),
            ..MakeOptions::default()
        };
        for glued in [false, true] {
            for printer in [false, true] {
                piece.assembly = if glued {
                    Assembly::Glued
                } else {
                    Assembly::Spaced {
                        gap: Um::new_checked(6_000).unwrap(),
                    }
                };
                let mut m = every.clone();
                normalise(&mut m, &piece, (3_000, crate::app::STOCK), printer);
                assert!(m.frame && !m.printed_frame, "the cut frame wins");
                assert!(!m.combs && !m.comb_ribs, "combs stand where it goes");
                assert!(m.frame_wall_um.is_none() && m.backlight_strip.is_none());
                assert!(!m.baffles && !m.printed_diffuser && !m.ring_grooves);
                assert_eq!(m.printed_keyhole, printer);
                assert_eq!(m.printed_jig, glued && printer);
                assert!(printer || !m.relief);
                let once = m.clone();
                normalise(&mut m, &piece, (3_000, crate::app::STOCK), printer);
                assert_eq!(m, once);
            }
        }
    }
}
