//! What the tests of the whole window share.

use super::cost::{Job, Takes, work_out};
use super::document::Opening;
use super::{App, Style, new_document, um};
use crate::io;
use eframe::egui;
use egui::Key;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use ll_engine::export::Woods;
use ll_engine::key::Lod;
use ll_engine::pipeline::{Evaluator, ProfilesIn};
use ll_export::time::{CutSettings, Motion};
use ll_gen::recipe::Wood;
use ll_model::profiles::LaserSoftware;
use ll_model::project::Document;
use ll_model::recipe::Recipe;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

pub(super) type Window = Harness<'static, App>;

/// A window with an empty LL Studio folder of its own.
pub(super) fn window() -> Window {
    window_with(|_| {})
}

pub(super) fn window_with(set: impl FnOnce(&mut App) + 'static) -> Window {
    let mut h = Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .build_eframe(|cc| {
            let mut app = App::new(&cc.egui_ctx);
            set(&mut app);
            app
        });
    h.run_steps(2);
    h
}

/// Runs the window until `f` holds.
pub(super) fn until(h: &mut Window, what: &str, f: impl Fn(&App) -> bool) {
    for _ in 0..6_000 {
        h.step();
        if f(h.state()) {
            h.run_steps(2);
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("{what}: {}", h.state().notices.last());
}

/// A window tall enough for both panels, with a piece made from `recipe`.
pub(super) fn piece_window(recipe: Recipe) -> Window {
    let mut h = Harness::builder()
        .with_size(egui::vec2(1440.0, 1500.0))
        .build_eframe(|cc| {
            let mut app = App::new(&cc.egui_ctx);
            let doc = super::made_document(recipe, false, Wood::PLY).unwrap();
            app.open_piece(Opening::made(doc));
            app
        });
    h.run_steps(4);
    drawn(&mut h);
    h
}

/// Runs the window until the piece as it is now has been drawn, if only
/// coarsely.
pub(super) fn drawn(h: &mut Window) {
    until(h, "drawn", |a| {
        a.eval.as_ref().is_some_and(|(rev, _, _)| *rev == a.rev)
    });
}

/// Types `n` into the number called `label`.
pub(super) fn type_in(h: &mut Window, label: &str, n: &str) {
    h.get_by_role_and_label(egui::Role::SpinButton, label)
        .click();
    h.run_steps(2);
    h.event(egui::Event::Text(n.to_owned()));
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(2);
}

pub(super) fn small() -> Document {
    new_document(3, 160, Style::Lace, false, Wood::PLY)
}

/// Opens a small new piece called `name`.
pub(super) fn new_piece(h: &mut Window, name: &str) {
    let mut doc = small();
    Arc::make_mut(&mut doc.project).name = name.to_owned();
    h.state_mut().open_piece(Opening::made(doc));
    h.run_steps(2);
}

pub(super) fn click(h: &mut Window, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(3);
}

/// Saves the piece under `name`, as Save as asks.
pub(super) fn save_as(h: &mut Window, name: &str) {
    h.state_mut().save_as();
    h.run_steps(2);
    type_name(h, name);
    press_save(h);
    until(h, "saved", |a| !a.unsaved());
}

/// Types `name` over the one the dialog has selected.
pub(super) fn type_name(h: &mut Window, name: &str) {
    let name_box = h.get_by_role_and_label(egui::Role::TextInput, "Name");
    name_box.type_text(name);
    h.run_steps(2);
}

/// The dialog's Save (the top bar has one too).
pub(super) fn press_save(h: &mut Window) {
    h.key_press(Key::Enter);
    h.run_steps(3);
}

pub(super) fn at(h: &Window, name: &str) -> PathBuf {
    io::project_path(Path::new(&h.state().export_dir), name)
}

pub(super) fn bytes(path: &Path) -> Vec<u8> {
    io::read_bytes(&path.display().to_string()).unwrap()
}

pub(super) fn projects(h: &Window) -> Vec<String> {
    let mut names: Vec<String> = io::list_projects(&h.state().export_dir, &[])
        .into_iter()
        .map(|f| f.name)
        .collect();
    names.sort();
    names
}

/// What `n` layers of `style`, `mm` across, take from sheets of
/// `stock` mm, `copies` times.
pub(super) fn takes(style: Style, n: u32, mm: i32, stock: i32, copies: usize) -> Takes {
    let builtins = ll_export::builtins::builtins().unwrap();
    let wood = builtins.material(super::DEFAULT_MATERIAL).unwrap();
    let machine = builtins.machine(&wood.machine).unwrap();
    let recipe = Recipe::new(style.id(), n, um(mm * 1_000));
    let piece = ll_gen::style::make(&recipe, Wood::PLY).unwrap();
    let profiles = ProfilesIn::new(wood, 3_000);
    let e = Evaluator::new(1 << 28).evaluate(&piece, profiles, Lod::Full);
    let job = Job {
        stock: (stock * 1_000, stock * 1_000),
        copies,
        woods: Woods {
            of_layer: Vec::new(),
            kerf: Vec::new(),
        },
        software: LaserSoftware::LightBurn,
        cuts: vec![CutSettings::of(wood)],
        motion: Motion::for_machine(machine),
    };
    work_out(&piece, &e.unwrap(), &job)
}
