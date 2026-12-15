//! The Piece section (M11): the open piece's style, shape, size, layer
//! count, assembly and light, changed live. A piece made from the New
//! piece window is rebuilt from its recipe as you drag ([`Edit::SetPiece`],
//! one undo step); what you chose in Make (frame, combs, LEDs, …) and
//! the gap depths stay. A piece opened from a file, or made by one of
//! Home's other windows, keeps its pattern: its assembly still changes
//! here, and its layers in the Layers panel.

use super::{App, Made, Style, build_piece};
use eframe::egui;
use ll_engine::coordinator::Msg;
use ll_engine::document::GestureId;
use ll_model::edit::Edit;
use ll_model::project::Assembly;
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
        self.seq += 1;
        self.engine.send(Msg::Edit {
            seq: self.seq,
            edit,
            gesture: self.gesture,
        });
    }

    /// Makes the open piece again from `m`, keeping its Make options, gap
    /// depths and assembly.
    pub(super) fn rebuild(&mut self, m: Made) {
        let now = Arc::clone(&self.doc.project.piece);
        let mut piece = build_piece(&m, self.wood());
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
        let piece = Arc::new(piece);
        // The undo history's pieces, with their recipes (the last 200).
        if self.made_log.len() >= 200 {
            self.made_log.remove(0);
        }
        self.made_log.push((Arc::clone(&piece), m.clone()));
        self.made = Some(m);
        self.send_edit(Edit::SetPiece(piece));
    }

    pub(super) fn piece_section(&mut self, ui: &mut egui::Ui) {
        let mut next = self.made.clone();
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
            ui.weak("Opened from a file or made in another window: its pattern stays as it is. Add, copy, remove and reorder its layers in Layers.");
        }
        if let Some(m) = next
            && self.made.as_ref().is_some_and(|old| changed(old, &m))
        {
            self.rebuild(m);
        }
    }

    /// The recipe's rows; changes go into `m`.
    fn recipe_rows(&mut self, ui: &mut egui::Ui, m: &mut Made) {
        const REBUILD: &str = "Makes the pattern again as you change it (one undo step: your own changes to the layers' patterns are undone with it, and come back with Undo)";
        let ornament = m.style == Style::Ornament;
        if !ornament && m.photo.is_none() {
            ui.label("Style");
            egui::ComboBox::from_id_salt("piece_style")
                .selected_text(m.style.word())
                .height(480.0)
                .show_ui(ui, |ui| {
                    for st in Style::ALL {
                        if !matches!(st, Style::Ornament | Style::Photo) {
                            ui.selectable_value(&mut m.style, st, st.word());
                        }
                    }
                })
                .response
                .on_hover_text(REBUILD);
            ui.end_row();
        }
        if m.silhouette.is_none() && m.photo.is_none() {
            ui.label("Shape");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut m.rect, false, "Round");
                ui.selectable_value(&mut m.rect, true, "Rectangle 3:4");
            });
            ui.end_row();
        }
        let range = if ornament { 50..=150 } else { 120..=290 };
        ui.label("Size");
        let r = ui
            .add(
                egui::DragValue::new(&mut m.diameter)
                    .range(range)
                    .suffix(" mm"),
            )
            .on_hover_text(if m.rect {
                "The height; the width is ¾ of it"
            } else {
                "Across the piece"
            });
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
            egui::ComboBox::from_id_salt("piece_texture")
                .selected_text(m.texture.map_or("none", ll_gen::texture::Kind::name))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut m.texture, None, "none");
                    for k in ll_gen::texture::Kind::ALL {
                        ui.selectable_value(&mut m.texture, Some(k), k.name());
                    }
                })
                .response
                .on_hover_text("Engrave the back layer where the layers in front let it show: stipple, halftone or hatch. Run the engrave layer before the cuts");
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
            if let Some(m) = self.made.as_mut() {
                m.glued = next == Assembly::Glued;
            }
            self.send_edit(Edit::SetAssembly(next));
        }
    }

    /// A silhouette's tagged regions (PLAN §8), each its own pattern on its
    /// own layer: a window in the layers in front, the base pattern behind.
    fn regions_rows(&mut self, ui: &mut egui::Ui, m: &mut Made) {
        let Some((_, regions, _)) = &m.silhouette else {
            return;
        };
        let mut names: Vec<String> = regions.iter().map(|(n, _)| n.clone()).collect();
        names.dedup();
        if names.is_empty() || m.style == Style::Ornament {
            return;
        }
        ui.add_space(4.0);
        ui.label("Regions").on_hover_text(
            "Shapes in the SVG with an id: each can have its own pattern on one layer (a window on the layers in front, the base pattern behind). Later regions win where they overlap",
        );
        let n = usize::try_from(m.layers).unwrap_or(5);
        for name in &names {
            let at = m.fills.iter().position(|(r, _, _)| r == name);
            let (mut fam, mut layer) =
                at.map_or((String::new(), n), |k| (m.fills[k].1.clone(), m.fills[k].2));
            ui.horizontal(|ui| {
                ui.label(name);
                egui::ComboBox::from_id_salt(("region", name.as_str()))
                    .selected_text(if fam.is_empty() { "none" } else { fam.as_str() })
                    .show_ui(ui, |ui| {
                        for f in REGION_FAMILIES {
                            ui.selectable_value(
                                &mut fam,
                                f.to_owned(),
                                if f.is_empty() { "none" } else { f },
                            );
                        }
                    });
                ui.add(
                    egui::DragValue::new(&mut layer)
                        .range(1..=n)
                        .prefix("layer "),
                );
            });
            match at {
                Some(k) if fam.is_empty() => {
                    m.fills.remove(k);
                }
                Some(k) => m.fills[k] = (name.clone(), fam, layer),
                None if !fam.is_empty() => m.fills.push((name.clone(), fam, layer)),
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

/// Whether the recipe changed in a way that makes the piece again.
fn changed(a: &Made, b: &Made) -> bool {
    a.style != b.style
        || a.layers != b.layers
        || a.diameter != b.diameter
        || a.rect != b.rect
        || a.backlit != b.backlit
        || a.dots != b.dots
        || a.texture != b.texture
        || a.fills != b.fills
}
