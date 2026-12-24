//! The New piece window (UI_DESIGN §4.2; M11): the style, shape, size,
//! layer count and options a new piece starts from. It replaces the New
//! bar that sat in the editor's top bar, where its settings looked as if
//! they changed the open piece. Opened from Home, the top bar's New
//! piece… and Ctrl N; dropping a photo or an SVG on the window opens it
//! with that file filled in.

use super::document::{Want, path_width};
use super::{App, Style};
use eframe::egui;

impl App {
    pub(super) fn new_piece_window(&mut self, ctx: &egui::Context) {
        if !self.new_open {
            return;
        }
        let mut open = true;
        let mut create = false;
        // Enter creates, unless a question about the open piece is up (its
        // answer is what Enter means then).
        let asking = self.work.asking.is_some();
        egui::Window::new("New piece")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(560.0)
            .show(ctx, |ui| {
                ui.strong("Style");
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
                ui.separator();
                self.new_shape_and_size(ui);
                ui.separator();
                if self.new_style != Style::Ornament {
                    self.new_options(ui);
                    ui.separator();
                }
                ui.horizontal(|ui| {
                    if ui
                        .button("Create")
                        .on_hover_text("Make the piece and open it (Enter)")
                        .clicked()
                        || (!asking && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                    {
                        create = true;
                    }
                    ui.label("Everything here can be changed afterwards in the Piece section, as you watch.");
                });
                if !self.message.is_empty() {
                    ui.label(&self.message);
                }
            });
        if create
            && self.load_new_svg()
            && let Some(piece) = self.new_piece()
        {
            // The window closes once the piece is open: an unsaved one asks
            // first, and can be kept.
            self.message.clear();
            self.open_piece(piece);
            return;
        }
        if !open {
            self.new_open = false;
        }
    }

    fn new_shape_and_size(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("new_shape")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.label("Shape");
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(!self.new_shape_svg && !self.new_rect, "Round")
                        .clicked()
                    {
                        (self.new_shape_svg, self.new_rect) = (false, false);
                    }
                    if ui
                        .selectable_label(!self.new_shape_svg && self.new_rect, "Rectangle 3:4")
                        .on_hover_text("The size is its height (3:4, portrait); the pattern sits in its inscribed circle")
                        .clicked()
                    {
                        (self.new_shape_svg, self.new_rect) = (false, true);
                    }
                    if ui
                        .selectable_label(self.new_shape_svg, "From an SVG")
                        .on_hover_text("The largest closed shape in the file, its longer side the size; the pattern is clipped to it inside a solid frame. You can drop an .svg file on the window")
                        .clicked()
                    {
                        self.new_shape_svg = true;
                    }
                });
                ui.end_row();
                if self.new_shape_svg {
                    ui.label("SVG file");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_svg_path)
                                .hint_text("path to an .svg, or drop one on the window")
                                .desired_width(path_width(320.0)),
                        );
                        self.browse(ui, Want::Shape);
                    });
                    ui.end_row();
                }
                if self.new_style == Style::Photo {
                    ui.label("Photo");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_photo_path)
                                .hint_text("path to a .png or .jpg, or drop one on the window")
                                .desired_width(path_width(320.0)),
                        )
                        .on_hover_text("A photo's light and shade cut in layers: bright parts at the front, shadows deep. Strong, simple lighting cuts best; crop so the subject fills the circle");
                        self.browse(ui, Want::Photo);
                    });
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut self.new_photo_depth, "Depth planes")
                        .on_hover_text("Lay the photo out by how near things are instead: the nearest share of the picture on the front layer, each layer behind it the next share back, light and shade breaking each plane's edge. LL Studio estimates the depth on this computer (Depth Anything V2 Small, which comes with the install) when you press Create; it takes a few seconds");
                    ui.end_row();
                    ui.label("Subject");
                    ui.horizontal(|ui| {
                        let path = self.new_photo_path.trim();
                        let picked = self
                            .new_subject
                            .as_ref()
                            .is_some_and(|(p, _)| p == path);
                        if ui
                            .button(if picked { "Change the subject…" } else { "Pick the subject…" })
                            .on_hover_text("Click on what the photo is of, and it comes forward onto the front layers while the rest is set back. LL Studio picks it out on this computer (MobileSAM, which comes with the install)")
                            .clicked()
                        {
                            self.pick_subject(ui.ctx());
                        }
                        if picked {
                            ui.label("picked");
                            if ui.small_button("Clear").clicked() {
                                self.new_subject = None;
                            }
                        } else {
                            ui.weak("none: the whole photo by its light and shade");
                        }
                    });
                    ui.end_row();
                }
                // Ornaments are small; layered pieces 120–290 mm.
                let range = if self.new_style == Style::Ornament {
                    50..=150
                } else {
                    120..=290
                };
                self.new_diameter = self.new_diameter.clamp(*range.start(), *range.end());
                ui.label("Size");
                ui.add(egui::DragValue::new(&mut self.new_diameter).range(range).suffix(" mm"));
                ui.end_row();
                if self.new_style != Style::Ornament {
                    ui.label("Layers");
                    ui.add(egui::DragValue::new(&mut self.new_layers).range(2..=9));
                    ui.end_row();
                }
            });
    }

    fn new_options(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("new_options")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.label("Assembly");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.new_glued, false, "Spaced")
                        .on_hover_text("Layers on spacer stacks, a gap between each");
                    ui.selectable_value(&mut self.new_glued, true, "Glued")
                        .on_hover_text("Flat, face to face, with pins and glue zones");
                });
                ui.end_row();
                ui.label("Light");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.new_backlit, "Backlit").on_hover_text(
                        "No back layer: a diffuser stands behind the piece and light comes through",
                    );
                    ui.checkbox(&mut self.new_dots, "Dots").on_hover_text(
                        "A ring of small holes through every layer's rim, lined up: backlit, a halo of light dots",
                    );
                });
                ui.end_row();
                ui.label("Back texture");
                egui::ComboBox::from_id_salt("new_texture")
                    .selected_text(self.new_texture.map_or("none", ll_gen::texture::Kind::name))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.new_texture, None, "none");
                        for k in ll_gen::texture::Kind::ALL {
                            ui.selectable_value(&mut self.new_texture, Some(k), k.name());
                        }
                    })
                    .response
                    .on_hover_text("Engrave the back layer where the layers in front let it show: stipple, halftone or hatch");
                ui.end_row();
            });
    }
}
