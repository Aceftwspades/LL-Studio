//! LL Studio desktop app (egui 0.37): the shell over the engine.
//!
//! First cut of the M2a GUI (UI_DESIGN §3.2): a layered mandala project with
//! a Design panel, Layers list, 2D-stack canvas, undo/redo and sheet export.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod app_icon;
mod controls;
mod dialogs;
mod engine;
mod icon;
mod io;
mod results_form;
mod theme;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("LL Studio")
            .with_icon(app_icon::window())
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([800.0, 500.0]),
        #[cfg(feature = "glow")]
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "LL Studio",
        options,
        Box::new(|cc| {
            Ok(Box::new(
                app::App::new(&cc.egui_ctx).with_render_state(cc.wgpu_render_state.clone()),
            ))
        }),
    )
}
