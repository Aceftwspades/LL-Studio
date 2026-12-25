//! The cutting guide (UI_DESIGN §4.6): what to check before you start, the
//! settings each operation needs, and the sheets in the order to cut them.

use super::App;
use super::wood::sheet_words;
use crate::controls::{Controls, Tone};
use crate::theme::{self, colors};
use eframe::egui;
use ll_engine::export::PartKind;
use ll_export::assembly::{Wood, settings};
use ll_model::profiles::LaserSoftware;
use ll_model::project::Outline;
use ll_model::words::{all_of, without_thickness};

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
        let Some(stock) = self.stock() else {
            return;
        };
        let several = stock.woods().len() > 1;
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
            let sensitisers = stock.woods().iter().filter(|m| m.sensitiser);
            let names: Vec<&str> = sensitisers.map(|m| without_thickness(&m.name)).collect();
            if !names.is_empty() {
                let names = all_of(&names);
                lines.push(format!(
                    "{names} dust and smoke can cause allergic reactions"
                ));
            }
            for l in lines {
                ui.label(format!("• {l}"));
            }
        });
        let once = if several { " for each wood" } else { "" };
        step(ui, 2, &format!("In {software}, once{once}"), |ui| {
            ui.label(match self.software {
                LaserSoftware::LightBurn => "Optimize cut path off (the file order is the cut order); layer 00 on Fill. Then set each layer:",
                LaserSoftware::Xcs | LaserSoftware::LaserGrbl => "Give each operation's file these settings (by its colour: 00 engrave, 01 score, 02 holes, 03 outlines):",
                LaserSoftware::Glowforge => "Set the steps in this order, one per colour:",
                LaserSoftware::K40Whisperer => "Run its three colours in this order. The power is the dial on the laser:",
            });
            let woods = stock.woods().iter().map(|m| Wood::of(m, &cutter));
            let woods: Vec<Wood> = woods.collect();
            let (alike, own) = settings(&woods);
            for l in alike {
                ui.label(format!("• {l}"));
            }
            for (wood, lines) in own {
                ui.add_space(4.0);
                ui.label(theme::strong(format!("For {wood}")));
                for l in lines {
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
            let (name, contents, wood) = self.sheet_of(&stock, k, &parts);
            let wood = &stock.woods()[wood].name;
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
            let with = if several {
                format!(" with the settings for {wood}")
            } else {
                String::new()
            };
            step(ui, k + 3, &format!("Sheet {}: {contents}", k + 1), |ui| {
                ui.label(format!("Load a {sheet} sheet of {wood}, {hold}."));
                ui.label(format!("{open}{with}, then Start.{time}"));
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
