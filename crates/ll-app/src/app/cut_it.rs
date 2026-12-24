//! The cutting guide (UI_DESIGN §4.6): what to check before you start, the
//! settings each operation needs, and the sheets in the order to cut them.

use super::App;
use super::wood::sheet_words;
use crate::controls::{Controls, Tone};
use crate::theme::{self, colors};
use eframe::egui;
use ll_engine::export::PartKind;
use ll_model::profiles::{Calibration, LaserSoftware};
use ll_model::project::Outline;

/// The widest a line of the guide gets: longer ones are hard to follow.
const WIDTH: f32 = 720.0;

/// A numbered step: its name, and under it what `add` writes.
fn step(ui: &mut egui::Ui, n: usize, name: &str, add: impl FnOnce(&mut egui::Ui)) {
    let c = colors(ui);
    ui.add_space(10.0);
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(24.0), egui::Sense::hover());
        ui.painter().circle_filled(rect.center(), 12.0, c.selection);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            n.to_string(),
            egui::FontId::new(13.0, theme::semibold()),
            c.on_selection,
        );
        ui.vertical(|ui| {
            ui.add_space(2.0);
            ui.label(theme::strong(name));
            add(ui);
        });
    });
}

impl App {
    /// What blocks the export, the laser software, the sheets, and the steps
    /// with each LightBurn layer's settings from the material (the SVG
    /// carries no speeds).
    pub(super) fn cut_it(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(24, 16))
                    .show(ui, |ui| {
                        ui.set_max_width(ui.available_width().min(WIDTH));
                        self.guide(ui);
                        // Clear of the toolbar.
                        ui.add_space(64.0);
                    });
            });
    }

    fn guide(&mut self, ui: &mut egui::Ui) {
        let software = ll_export::adapter::name(self.software);
        ui.label(egui::RichText::new("Cut it").text_style(theme::title()));
        ui.label(format!("For {software} (change it under Export)."));
        for n in ll_export::adapter::notes(self.software) {
            ui.weak(n);
        }
        self.update_parts();
        self.bed_notice(ui);
        let sheet = sheet_words(self.sheet());
        let Some(plan) = self.plan() else {
            ui.notice(
                Tone::Error,
                format!("It doesn't fit {sheet} sheets. Its size, and theirs, are under Design."),
            );
            return;
        };
        let piece = &self.doc.project.piece;
        let sheets = plan.iter().map(|p| p.sheet).max().map_or(0, |m| m + 1);
        let m = self
            .profiles
            .as_ref()
            .and_then(|b| b.material(&self.material))
            .cloned();
        let wood = m
            .as_ref()
            .map_or_else(|| self.material.clone(), |m| m.name.clone());
        let cutter = self.cutter();
        step(ui, 1, "Before you start", |ui| {
            let air = match self.shell.air_assist.as_deref() {
                Some("none") => "No air assist: expect more char, and watch for flare-ups",
                Some("auto") => "Air assist: the laser switches it",
                _ => "Switch the air assist on by hand",
            };
            let mut lines = vec![
                cutter.eyes().to_owned(),
                air.to_owned(),
                "Exhaust on, vented outdoors; an extinguisher within reach".to_owned(),
                "Honeycomb or a metal tray under the wood".to_owned(),
                "Stay with the laser while it runs".to_owned(),
            ];
            if cutter.has_kerf_offset() {
                lines.push(format!("{software}'s kerf offset at 0 on every layer"));
            }
            if m.as_ref().is_some_and(|m| m.sensitiser) {
                lines.push(format!(
                    "{wood} dust and smoke can cause allergic reactions"
                ));
            }
            for l in lines {
                ui.label(format!("• {l}"));
            }
        });
        step(ui, 2, &format!("In {software}, once"), |ui| {
            ui.label(match self.software {
                LaserSoftware::LightBurn => "Optimize cut path off (the file order is the cut order); layer 00 on Fill. Then set each layer:",
                LaserSoftware::Xcs | LaserSoftware::LaserGrbl => "Give each operation's file these settings (by its colour: 00 engrave, 01 score, 02 holes, 03 outlines):",
                LaserSoftware::Glowforge => "Set the steps in this order, one per colour:",
                LaserSoftware::K40Whisperer => "Run its three colours in this order. The power is the dial on the laser:",
            });
            if let Some(m) = &m {
                for l in cutter.settings(
                    m.speed_um_s,
                    m.passes,
                    matches!(m.calibration, Calibration::Tested(_)),
                ) {
                    ui.label(format!("• {l}"));
                }
            }
        });
        for k in 0..sheets {
            let parts: Vec<PartKind> = plan
                .iter()
                .filter(|p| p.sheet == k)
                .map(|p| p.kind)
                .collect();
            let (mut name, mut contents) = self.sheet_name(k, &parts);
            let mut sheet_wood = wood.clone();
            // The front in its own wood: its sheet is named for it.
            if let Some(f) = self.front_material()
                && parts.contains(&PartKind::Layer(piece.layers.len() - 1))
            {
                let stem = name.strip_suffix(".svg").unwrap_or(&name).to_owned();
                name = format!("{stem}_{}.svg", f.id);
                contents.push_str(&format!(" (in {})", f.name));
                sheet_wood = f.name;
            }
            let time = self
                .last_export
                .iter()
                .find(|(n, _, _)| *n == name)
                .map(|(_, _, t)| format!(" It takes about {t}."))
                .unwrap_or_default();
            let hold = if matches!(piece.outline, Outline::Circle { .. }) {
                "pins or magnets on the scored crosses"
            } else {
                "pins or magnets near each part"
            };
            let open = if matches!(self.software, LaserSoftware::LaserGrbl | LaserSoftware::Xcs) {
                let stem = name.strip_suffix(".svg").unwrap_or(&name);
                format!("Open {stem}_1-…, _2-… in number order, one operation each")
            } else {
                format!("Open {name}")
            };
            step(ui, k + 3, &format!("Sheet {}: {contents}", k + 1), |ui| {
                ui.label(format!("Load a {sheet} sheet of {sheet_wood}, {hold}."));
                ui.label(format!("{open}, then Start.{time}"));
            });
        }
        ui.add_space(14.0);
        ui.separator();
        if !self.last_total.is_empty() {
            ui.label(format!(
                "Cutting time in all: {} (an estimate until a sheet is timed).",
                self.last_total
            ));
        }
        let to = crate::io::export_for(&self.export_dir, &self.title());
        ui.weak(format!(
            "Export writes these files to {} (Export, left).",
            to.dir().display()
        ));
    }
}
