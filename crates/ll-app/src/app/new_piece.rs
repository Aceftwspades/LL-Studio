//! The New piece window (UI_DESIGN §4.2; M11): the style, shape, size,
//! layer count and options a new piece starts from. It replaces the New
//! bar that sat in the editor's top bar, where its settings looked as if
//! they changed the open piece. Opened from Home, the Project menu and
//! Ctrl N; dropping a photo or an SVG on the window opens it with that
//! file filled in.

use super::document::Want;
use super::tools::file_row;
use super::{App, Style};
use crate::controls::{Controls, Primary, Tone, amount, tally};
use crate::theme::{self, colors};
use eframe::egui;
use egui::{ComboBox, Label, RichText, Ui};

/// The sizes a new piece can have, in mm: an ornament's small.
pub(super) fn sizes(style: Style) -> core::ops::RangeInclusive<i32> {
    if style == Style::Ornament {
        50..=150
    } else {
        120..=290
    }
}

impl App {
    /// The new piece's size in mm and its layers of wood: as picked, or the
    /// nearest its style goes to.
    pub(super) fn new_measures(&self) -> (i32, u32) {
        let mm = sizes(self.new_style);
        let (layers, _) = self.new_style.wooden_layers(self.new_backlit);
        (
            self.new_diameter.clamp(*mm.start(), *mm.end()),
            self.new_layers.clamp(*layers.start(), *layers.end()),
        )
    }

    pub(super) fn new_piece_body(&mut self, ui: &mut Ui) {
        ui.section("Style", true, |ui| {
            egui::Grid::new("new_styles")
                .num_columns(3)
                .spacing([6.0, 4.0])
                .show(ui, |ui| {
                    for (k, st) in Style::ALL.into_iter().enumerate() {
                        ui.selectable_value(&mut self.new_style, st, st.name());
                        if k % 3 == 2 {
                            ui.end_row();
                        }
                    }
                });
        });
        ui.section("Shape and size", true, |ui| self.new_shape_and_size(ui));
        if self.new_style != Style::Ornament {
            ui.section("How it's made", true, |ui| self.new_options(ui));
        }
    }

    pub(super) fn new_piece_foot(&mut self, ui: &mut Ui) {
        // Enter creates, unless a question, a list or the commands are up:
        // then it's theirs.
        let ctx = ui.ctx();
        let theirs = self.work.asking.is_some()
            || self.palette_open
            || egui::Popup::is_any_open(ctx)
            || ctx.memory(|m| m.top_modal_layer().is_some());
        let enter = !theirs && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let create = ui
            .add(Primary("Create"))
            .on_hover_text("Make the piece and open it (Enter)")
            .clicked();
        if self.new_problem.is_empty() {
            let words = "Everything here can be changed afterwards, as you watch.";
            ui.add(Label::new(theme::small(words, ui)).wrap());
        } else {
            let c = colors(ui);
            let words = RichText::new(&self.new_problem).color(c.error);
            let (at, _) = ui.allocate_exact_size(egui::Vec2::splat(17.0), egui::Sense::hover());
            Tone::Error.icon().paint(ui.painter(), at, c.error);
            ui.add(Label::new(words).wrap());
        }
        if !(create || enter) {
            return;
        }
        match self.load_new_svg().and_then(|()| self.new_piece()) {
            // The window closes once the piece is open: an unsaved one asks
            // first, and can be kept.
            Ok(piece) => {
                self.new_problem.clear();
                self.open_piece(piece);
            }
            Err(e) => self.new_problem = e,
        }
    }

    fn new_shape_and_size(&mut self, ui: &mut Ui) {
        let mut want = None;
        ui.row("Shape", |ui, _| {
            let mut shape = (self.new_shape_svg, self.new_rect && !self.new_shape_svg);
            let changed = ui.choose(
                &mut shape,
                &[
                    ((false, false), None, "Round", ""),
                    (
                        (false, true),
                        None,
                        "Rectangle 3:4",
                        "Upright; its size is its height, and the pattern sits in the circle that fits",
                    ),
                    (
                        (true, false),
                        None,
                        "From an SVG",
                        "The largest closed shape in the file, its longer side the size: the pattern fills it inside a solid frame. You can also drop an .svg on the window",
                    ),
                ],
            );
            if changed {
                self.new_shape_svg = shape.0;
                if !shape.0 {
                    self.new_rect = shape.1;
                }
            }
        });
        if self.new_shape_svg {
            let words = (
                "SVG file",
                "a drawing (.svg)",
                "The shape the piece is cut to",
            );
            if file_row(ui, words, &mut self.new_svg_path) {
                want = Some(Want::Shape);
            }
        }
        if self.new_style == Style::Photo {
            let words = (
                "Photo",
                "a picture (.png or .jpg)",
                "Its light and shade cut in layers: bright parts at the front, shadows deep. Strong, simple lighting cuts best; crop it so the subject fills the circle",
            );
            if file_row(ui, words, &mut self.new_photo_path) {
                want = Some(Want::Photo);
            }
            self.photo_rows(ui);
        }
        // Only what's changed here is kept: looking at a style that goes no
        // further than four layers doesn't make the next one's four.
        let (mm, layers) = self.new_measures();
        let range = sizes(self.new_style);
        let range = f64::from(*range.start())..=f64::from(*range.end());
        let mut mm = f64::from(mm);
        let words = ("Size", "Its diameter, or its longer side");
        if amount(ui, words, &mut mm, range, (0, " mm")) {
            #[expect(clippy::cast_possible_truncation, reason = "50 to 290")]
            let mm = mm.round() as i32;
            self.new_diameter = mm;
        }
        let (range, _) = self.new_style.wooden_layers(self.new_backlit);
        let mut n = layers;
        if range.start() < range.end() && tally(ui, ("Layers", "Of wood"), &mut n, range) {
            self.new_layers = n;
        }
        if let Some(w) = want {
            self.want_file(w);
        }
    }

    /// How a photo is laid out in depth, and what it's of.
    fn photo_rows(&mut self, ui: &mut Ui) {
        ui.row("Depth", |ui, _| {
            ui.check(&mut self.new_photo_depth, "Depth planes")
                .on_hover_text("Lay the photo out by how near things are instead: the nearest share of the picture on the front layer, each layer behind it the next share back, light and shade breaking each plane's edge. LL Studio estimates the depth on this computer (Depth Anything V2 Small, which comes with the install) when you press Create; it takes a few seconds");
        });
        ui.row("Subject", |ui, _| {
            let path = self.new_photo_path.trim();
            let picked = self.new_subject.as_ref().is_some_and(|(p, _)| p == path);
            let words = if picked {
                "Change the subject…"
            } else {
                "Pick the subject…"
            };
            if ui
                .button(words)
                .on_hover_text("Click on what the photo is of, and it comes forward onto the front layers while the rest is set back. LL Studio picks it out on this computer (MobileSAM, which comes with the install)")
                .clicked()
            {
                self.pick_subject();
            }
            if !picked {
                ui.weak("None: the whole photo");
            } else if ui.button("Clear").clicked() {
                self.new_subject = None;
            }
        });
    }

    fn new_options(&mut self, ui: &mut Ui) {
        ui.row("Assembly", |ui, _| {
            ui.choose(
                &mut self.new_glued,
                &[
                    (
                        false,
                        None,
                        "Spaced",
                        "On stacks of spacers, a gap between each",
                    ),
                    (
                        true,
                        None,
                        "Glued",
                        "Flat, face to face, with pins and glue zones",
                    ),
                ],
            );
        });
        ui.row("Light", |ui, _| {
            ui.check(&mut self.new_backlit, "Backlit").on_hover_text(
                "No back layer: a diffuser stands behind the piece and light comes through",
            );
            ui.check(&mut self.new_dots, "Dots").on_hover_text(
                "A ring of small holes through every layer's rim, lined up: backlit, a halo of light dots",
            );
        });
        ui.row("Back texture", |ui, id| {
            let name =
                |t: Option<ll_gen::texture::Kind>| t.map_or("None", ll_gen::texture::Kind::name);
            let combo = ComboBox::from_id_salt("new_texture").selected_text(name(self.new_texture));
            let r = ui.pick(combo, |ui| {
                ui.selectable_value(&mut self.new_texture, None, name(None));
                for k in ll_gen::texture::Kind::ALL {
                    ui.selectable_value(&mut self.new_texture, Some(k), name(Some(k)));
                }
            });
            r.response
                .labelled_by(id)
                .on_hover_text("Engraved on the back layer where the layers in front let it show");
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::window::Window;
    use super::*;
    use egui::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;

    /// Looking at a style with fewer layers, or at the small ornaments,
    /// doesn't change what the next one starts from.
    #[test]
    fn what_was_picked_stays_picked_from_style_to_style() {
        let mut h = Harness::builder()
            .with_size(egui::vec2(1_440.0, 900.0))
            .build_eframe(|cc| {
                let mut app = App::new(&cc.egui_ctx);
                app.open_window(Window::NewPiece);
                app
            });
        h.run_steps(3);
        let says = |h: &Harness<'_, App>, what: &str| {
            h.query_by_role_and_label(Role::SpinButton, what)
                .map(|n| n.value().unwrap_or_default())
        };
        let mut look = |style: Style, layers: Option<&str>, size: &str| {
            h.get_by_label(style.name()).click();
            h.run_steps(3);
            assert_eq!(says(&h, "Layers").as_deref(), layers, "{}", style.name());
            assert_eq!(says(&h, "Size").as_deref(), Some(size), "{}", style.name());
        };
        look(Style::Lace, Some("5"), "260 mm");
        look(Style::Moire, Some("4"), "260 mm");
        look(Style::OpArt, None, "260 mm");
        look(Style::Ornament, None, "150 mm");
        look(Style::Lace, Some("5"), "260 mm");
        // A backlit piece has as many layers of wood as it says.
        h.get_by_label("Backlit").click();
        h.run_steps(2);
        assert_eq!(says(&h, "Layers").as_deref(), Some("5"));
        h.get_by_label("Create").click();
        h.run_steps(3);
        let piece = &h.state().doc.project.piece;
        assert!(piece.make.backlit && piece.layers.len() == 5);
    }
}
