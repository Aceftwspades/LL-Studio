//! The Piece section (M11): the open piece's style, shape, size, layer
//! count, assembly and light, changed live. A piece made from a style is
//! rebuilt from its recipe as you drag ([`Edit::Remake`], one undo step),
//! also after it's saved and opened again (the project keeps the recipe);
//! what you chose in Make (frame, combs, LEDs, …) and the gap depths
//! stay. A piece made by one of Home's other windows, or by an LL Studio
//! that didn't keep the recipe, keeps its pattern: its assembly still
//! changes here, and its layers in the Layers panel.

use super::{App, Style, um};
use eframe::egui;
use ll_engine::coordinator::Msg;
use ll_engine::document::GestureId;
use ll_gen::texture::Kind;
use ll_model::edit::Edit;
use ll_model::project::Assembly;
use ll_model::recipe::{Fill, Recipe};
use ll_model::units::Um;
use std::sync::Arc;

impl App {
    /// A drag on `resp` is one undo step: opens the gesture on the drag's
    /// start and closes it on its end.
    pub(super) fn track_gesture(&mut self, resp: &egui::Response) {
        if resp.drag_started() {
            self.gesture = Some(GestureId(self.next_gesture));
            self.next_gesture += 1;
        }
        if resp.drag_stopped()
            && let Some(g) = self.gesture.take()
        {
            self.engine.send(Msg::GestureEnd(g));
        }
    }

    /// Sends one edit, in the open gesture if there is one.
    pub(super) fn send_edit(&mut self, edit: Edit) {
        if self.newer_only("change") {
            return;
        }
        self.seq += 1;
        self.engine.send(Msg::Edit {
            seq: self.seq,
            edit,
            gesture: self.gesture,
        });
    }

    /// Makes the open piece again from `recipe`, keeping its Make options,
    /// gap depths and assembly.
    pub(super) fn rebuild(&mut self, recipe: Recipe) {
        let now = Arc::clone(&self.doc.project.piece);
        let Some(mut piece) = ll_gen::style::make(&recipe, self.wood()) else {
            return;
        };
        let backlit = piece.make.backlit;
        piece.make = now.make.clone();
        piece.make.backlit = backlit;
        let n = piece.layers.len();
        piece
            .make
            .printed_layers
            .retain(|l| usize::try_from(l.layer).is_ok_and(|k| k < n));
        piece
            .make
            .led_rings
            .retain(|r| usize::try_from(r.gap).is_ok_and(|k| k + 1 < n));
        if now.gaps.len() + 1 == n {
            piece.gaps.clone_from(&now.gaps);
        }
        piece.assembly = now.assembly;
        // The front stays selected through a change of layer count.
        self.selected = if self.selected + 1 >= now.layers.len() {
            n.saturating_sub(1)
        } else {
            self.selected.min(n.saturating_sub(1))
        };
        self.hidden.clear();
        self.solo = None;
        self.send_edit(Edit::Remake {
            piece: Arc::new(piece),
            recipe: Arc::new(recipe),
        });
    }

    pub(super) fn piece_section(&mut self, ui: &mut egui::Ui) {
        // A style this version doesn't know keeps its pattern as it is.
        let old = self
            .doc
            .project
            .recipe
            .clone()
            .filter(|r| Style::from_id(&r.style).is_some());
        let mut next = old.as_deref().cloned();
        egui::Grid::new("piece")
            .num_columns(2)
            .spacing([10.0, 6.0])
            .show(ui, |ui| {
                if let Some(m) = next.as_mut() {
                    self.recipe_rows(ui, m);
                }
                self.assembly_row(ui);
            });
        if let Some(m) = next.as_mut() {
            self.regions_rows(ui, m);
        } else {
            ui.weak("This piece wasn't made from a style, so its pattern stays as it is. Add, copy, remove and reorder its layers in Layers.");
        }
        if let Some(m) = next
            && old.as_deref() != Some(&m)
        {
            self.rebuild(m);
        }
    }

    /// The recipe's rows; changes go into `m`.
    fn recipe_rows(&mut self, ui: &mut egui::Ui, m: &mut Recipe) {
        const REBUILD: &str = "Makes the pattern again as you change it (one undo step: your own changes to the layers' patterns are undone with it, and come back with Undo)";
        let mut style = Style::from_id(&m.style).unwrap_or(Style::Lace);
        let ornament = style == Style::Ornament;
        if !ornament && m.photo.is_none() {
            ui.label("Style");
            egui::ComboBox::from_id_salt("piece_style")
                .selected_text(style.name())
                .height(480.0)
                .show_ui(ui, |ui| {
                    for st in Style::ALL {
                        if !matches!(st, Style::Ornament | Style::Photo) {
                            ui.selectable_value(&mut style, st, st.name());
                        }
                    }
                })
                .response
                .on_hover_text(REBUILD);
            ui.end_row();
            if style.id() != m.style {
                style.id().clone_into(&mut m.style);
            }
        }
        if m.shape.is_none() && m.photo.is_none() {
            ui.label("Shape");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut m.rect, false, "Round");
                ui.selectable_value(&mut m.rect, true, "Rectangle 3:4");
            });
            ui.end_row();
        }
        let range = if ornament { 50..=150 } else { 120..=290 };
        ui.label("Size");
        let mut mm = m.size.get() / 1_000;
        let r = ui
            .add(egui::DragValue::new(&mut mm).range(range).suffix(" mm"))
            .on_hover_text(if m.rect {
                "The height; the width is ¾ of it"
            } else {
                "Across the piece"
            });
        if mm != m.size.get() / 1_000 {
            m.size = um(mm * 1_000);
        }
        self.track_gesture(&r);
        ui.end_row();
        if !ornament {
            ui.label("Layers");
            let r = ui
                .add(egui::DragValue::new(&mut m.layers).range(2..=9))
                .on_hover_text(REBUILD);
            self.track_gesture(&r);
            ui.end_row();
            ui.label("Light");
            ui.horizontal(|ui| {
                ui.checkbox(&mut m.backlit, "Backlit").on_hover_text(
                    "No back layer: a diffuser stands behind the piece and light comes through. The Stack view glows where light passes straight through every layer",
                );
                ui.checkbox(&mut m.dots, "Dots").on_hover_text(
                    "A ring of small holes through every layer's rim, lined up: backlit, a halo of light dots",
                );
            });
            ui.end_row();
            ui.label("Back texture");
            let now = m.texture.as_deref().and_then(Kind::parse);
            let mut texture = now;
            egui::ComboBox::from_id_salt("piece_texture")
                .selected_text(texture.map_or("none", Kind::name))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut texture, None, "none");
                    for k in Kind::ALL {
                        ui.selectable_value(&mut texture, Some(k), k.name());
                    }
                })
                .response
                .on_hover_text("Engrave the back layer where the layers in front let it show: stipple, halftone or hatch. Run the engrave layer before the cuts");
            if texture != now {
                m.texture = texture.map(|k| k.name().to_owned());
            }
            ui.end_row();
        }
    }

    /// Spaced (with its gap) or glued: an edit of its own, no rebuild.
    fn assembly_row(&mut self, ui: &mut egui::Ui) {
        if self.doc.project.piece.layers.len() < 2 {
            return;
        }
        let now = self.doc.project.piece.assembly;
        let mut next = now;
        ui.label("Assembly");
        ui.horizontal(|ui| {
            let spaced = matches!(now, Assembly::Spaced { .. });
            if ui
                .selectable_label(spaced, "Spaced")
                .on_hover_text("Layers on spacer stacks, a gap between each")
                .clicked()
                && !spaced
            {
                next = Assembly::Spaced {
                    gap: Um::new_checked(6_000).unwrap_or(Um::ZERO),
                };
            }
            if ui
                .selectable_label(!spaced, "Glued")
                .on_hover_text("Flat, face to face, with pins and glue zones")
                .clicked()
            {
                next = Assembly::Glued;
            }
            if let Assembly::Spaced { gap } = now {
                let mut mm = f64::from(gap.get()) / 1_000.0;
                let r = ui
                    .add(
                        egui::DragValue::new(&mut mm)
                            .speed(0.25)
                            .range(1.0..=40.0)
                            .suffix(" mm gap"),
                    )
                    .on_hover_text(
                        "The gap between layers (each gap can have its own depth under Make)",
                    );
                self.track_gesture(&r);
                if r.changed()
                    && let Ok(g) = Um::from_mm_f64(mm)
                {
                    next = Assembly::Spaced { gap: g };
                }
            }
        });
        ui.end_row();
        if next != now {
            self.send_edit(Edit::SetAssembly(next));
        }
    }

    /// A silhouette's tagged regions (PLAN §8), each its own pattern on its
    /// own layer: a window in the layers in front, the base pattern behind.
    fn regions_rows(&mut self, ui: &mut egui::Ui, m: &mut Recipe) {
        let Some(shape) = &m.shape else {
            return;
        };
        let mut names: Vec<String> = shape.regions.iter().map(|(n, _)| n.clone()).collect();
        names.dedup();
        if names.is_empty() || m.style == Style::Ornament.id() {
            return;
        }
        ui.add_space(4.0);
        ui.label("Regions").on_hover_text(
            "Shapes in the SVG with an id: each can have its own pattern on one layer (a window on the layers in front, the base pattern behind). Later regions win where they overlap",
        );
        for name in &names {
            let at = m.fills.iter().position(|f| f.region == *name);
            let mut fill = at.map_or_else(
                || Fill {
                    region: name.clone(),
                    family: String::new(),
                    layer: m.layers,
                },
                |k| m.fills[k].clone(),
            );
            ui.horizontal(|ui| {
                ui.label(name);
                let word = |f: &str| if f.is_empty() { "none" } else { f }.to_owned();
                egui::ComboBox::from_id_salt(("region", name.as_str()))
                    .selected_text(word(&fill.family))
                    .show_ui(ui, |ui| {
                        for f in REGION_FAMILIES {
                            ui.selectable_value(&mut fill.family, f.to_owned(), word(f));
                        }
                    });
                ui.add(
                    egui::DragValue::new(&mut fill.layer)
                        .range(1..=m.layers)
                        .prefix("layer "),
                );
            });
            match at {
                Some(k) if fill.family.is_empty() => {
                    m.fills.remove(k);
                }
                Some(k) => m.fills[k] = fill,
                None if !fill.family.is_empty() => m.fills.push(fill),
                None => {}
            }
        }
    }
}

/// The families a region can be filled with ("" = none).
const REGION_FAMILIES: [&str; 15] = [
    "",
    "lace",
    "web",
    "rosette",
    "islamic",
    "voronoi",
    "sunflower",
    "apollonian",
    "doyle",
    "dotfield",
    "kumiko",
    "truchet",
    "penrose",
    "flow",
    "solid",
];
