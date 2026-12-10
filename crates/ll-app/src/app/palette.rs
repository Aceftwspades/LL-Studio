//! The command palette (UI_DESIGN §2, §7): Ctrl K, type to filter, Enter
//! runs the first match, Esc closes. Every command is also a button
//! somewhere; the palette is the fast way, not the only one.

use super::{App, Screen, View};
use crate::io;
use eframe::egui;
use ll_engine::coordinator::Msg;

/// What a palette entry does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cmd {
    Home,
    NewPiece,
    Undo,
    Redo,
    Export,
    Save,
    Stack,
    Exploded,
    Sheets,
    CutIt,
    Results,
    Preferences,
    SaveTestFile,
    Setup,
}

/// Undo's keys, as this system writes them (Cmd on a Mac).
pub(crate) const UNDO_KEYS: &str = if cfg!(target_os = "macos") {
    "Cmd Z"
} else {
    "Ctrl Z"
};
/// Redo's keys: Shift Cmd Z on a Mac (Ctrl Y and Ctrl Shift Z elsewhere;
/// both work everywhere).
pub(crate) const REDO_KEYS: &str = if cfg!(target_os = "macos") {
    "Shift Cmd Z"
} else {
    "Ctrl Y"
};

const COMMANDS: [(Cmd, &str, &str); 14] = [
    (Cmd::NewPiece, "New piece", "from the New bar's choices"),
    (Cmd::Home, "Home", "close this piece"),
    (Cmd::Undo, "Undo", UNDO_KEYS),
    (Cmd::Redo, "Redo", REDO_KEYS),
    (
        Cmd::Export,
        "Export sheets",
        "LightBurn SVGs and the assembly sheet",
    ),
    (Cmd::Save, "Save project", ".llproj in the export folder"),
    (Cmd::Stack, "View: Stack", "the layers from the front"),
    (Cmd::Exploded, "View: Exploded", "every layer side by side"),
    (Cmd::Sheets, "View: Sheets", "the sheets as they'll be cut"),
    (
        Cmd::CutIt,
        "View: Cut it",
        "settings and steps at the laser",
    ),
    (
        Cmd::Results,
        "Enter test-cut results",
        "for the current wood",
    ),
    (Cmd::SaveTestFile, "Save test file", "the mini test cut"),
    (
        Cmd::Preferences,
        "Preferences",
        "folder, laser software, timing",
    ),
    (Cmd::Setup, "Run setup again", "the first-run questions"),
];

/// The commands matching `q` (every word, in the name or the hint).
fn find(q: &str) -> Vec<(Cmd, &'static str, &'static str)> {
    let q = q.trim().to_lowercase();
    COMMANDS
        .iter()
        .copied()
        .filter(|(_, name, hint)| {
            q.is_empty()
                || q.split_whitespace()
                    .all(|w| name.to_lowercase().contains(w) || hint.to_lowercase().contains(w))
        })
        .collect()
}

impl App {
    fn matches(&self) -> Vec<(Cmd, &'static str, &'static str)> {
        find(&self.palette)
    }

    fn run(&mut self, ctx: &egui::Context, c: Cmd) {
        match c {
            Cmd::Home => self.screen = Screen::Home,
            Cmd::NewPiece => {
                self.restart(ctx);
                self.claim_new(io::now_ms());
                self.screen = Screen::Editor;
            }
            Cmd::Undo => self.engine.send(Msg::Undo),
            Cmd::Redo => self.engine.send(Msg::Redo),
            Cmd::Export => {
                self.export_sheets();
            }
            Cmd::Save => self.engine.send(Msg::Save),
            Cmd::Stack => self.view = View::Stack,
            Cmd::Exploded => self.view = View::Exploded,
            Cmd::Sheets => self.view = View::Sheets,
            Cmd::CutIt => self.view = View::CutIt,
            Cmd::Results => {
                self.results = Some(crate::results_form::ResultsForm::new(io::today()));
            }
            Cmd::Preferences => self.prefs.open = true,
            Cmd::SaveTestFile => match io::write_test_cut(&self.export_dir) {
                Ok(path) => self.message = format!("Wrote {path}."),
                Err(e) => self.message = e,
            },
            Cmd::Setup => self.first_run_step = 1,
        }
        if matches!(
            c,
            Cmd::Stack
                | Cmd::Exploded
                | Cmd::Sheets
                | Cmd::CutIt
                | Cmd::Undo
                | Cmd::Redo
                | Cmd::Export
                | Cmd::Save
        ) {
            self.screen = Screen::Editor;
        }
    }

    pub(super) fn palette_window(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::K)) {
            self.palette_open = !self.palette_open;
            self.palette.clear();
        }
        if !self.palette_open {
            return;
        }
        let found = self.matches();
        let mut pick = None;
        let modal = egui::Modal::new(egui::Id::unique("palette")).show(ctx, |ui| {
            ui.set_width(420.0);
            let l = ui.label("Command").id;
            let edit = ui
                .add(
                    egui::TextEdit::singleline(&mut self.palette)
                        .hint_text("type to find a command"),
                )
                .labelled_by(l);
            edit.request_focus();
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                pick = found.first().map(|f| f.0);
            }
            for (c, name, hint) in &found {
                ui.horizontal(|ui| {
                    if ui.button(*name).clicked() {
                        pick = Some(*c);
                    }
                    ui.weak(*hint);
                });
            }
            if found.is_empty() {
                ui.weak("No command matches.");
            }
        });
        if modal.should_close() {
            self.palette_open = false;
        }
        if let Some(c) = pick {
            self.palette_open = false;
            self.run(ctx, c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_narrows_the_commands() {
        assert_eq!(find("").len(), COMMANDS.len());
        let cut: Vec<Cmd> = find("cut").iter().map(|c| c.0).collect();
        assert!(cut.contains(&Cmd::CutIt) && cut.contains(&Cmd::Results));
        assert_eq!(find("view sheets")[0].0, Cmd::Sheets);
        assert!(find("zebra").is_empty());
    }
}
