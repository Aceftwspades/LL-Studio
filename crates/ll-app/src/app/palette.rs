//! The command palette (UI_DESIGN §2, §7): Ctrl K, type to filter, Enter
//! runs the first match, Esc closes. Every command is also a button
//! somewhere; the palette is the fast way, not the only one.

use super::document::{Leave, keys};
use super::{App, Screen, View, Workspace};
use crate::io;
use eframe::egui;
use egui::KeyboardShortcut;
use ll_engine::coordinator::Msg;

/// What a palette entry does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cmd {
    Home,
    NewPiece,
    Open,
    Save,
    SaveAs,
    Rename,
    ShowInFolder,
    Discarded,
    Undo,
    Redo,
    Export,
    Stack,
    Exploded,
    Sheets,
    CutIt,
    Results,
    Preferences,
    SaveTestFile,
    Setup,
}

impl Cmd {
    /// Its keys, if it has any.
    fn keys(self) -> Option<KeyboardShortcut> {
        match self {
            Cmd::Home => Some(keys::CLOSE),
            Cmd::NewPiece => Some(keys::NEW),
            Cmd::Open => Some(keys::OPEN),
            Cmd::Save => Some(keys::SAVE),
            Cmd::SaveAs => Some(keys::SAVE_AS),
            Cmd::Undo => Some(keys::UNDO),
            Cmd::Redo => Some(keys::REDO),
            Cmd::Preferences => Some(keys::PREFS),
            _ => None,
        }
    }

    /// Whether it works on Home, with no piece open.
    fn anywhere(self) -> bool {
        matches!(
            self,
            Cmd::NewPiece
                | Cmd::Open
                | Cmd::Discarded
                | Cmd::Results
                | Cmd::Preferences
                | Cmd::SaveTestFile
                | Cmd::Setup
        )
    }
}

const COMMANDS: [(Cmd, &str, &str); 19] = [
    (Cmd::NewPiece, "New piece…", ""),
    (Cmd::Open, "Open…", "a project"),
    (Cmd::Save, "Save", "the project"),
    (Cmd::SaveAs, "Save as…", "under another name"),
    (Cmd::Rename, "Rename…", "the project"),
    (Cmd::ShowInFolder, "Show in folder", "the project's file"),
    (Cmd::Home, "Home", "close this piece"),
    (Cmd::Undo, "Undo", ""),
    (Cmd::Redo, "Redo", ""),
    (
        Cmd::Export,
        "Export sheets",
        "LightBurn SVGs and the assembly sheet",
    ),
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
        Cmd::Discarded,
        "Recover discarded work…",
        "from the last 7 days",
    ),
    (
        Cmd::Preferences,
        "Preferences",
        "folder, laser software, timing",
    ),
    (Cmd::Setup, "Run setup again", "the first-run questions"),
];

/// The commands matching `q` (every word, in the name or the hint); on Home,
/// only the ones that need no piece.
fn find(q: &str, piece: bool) -> Vec<(Cmd, &'static str, &'static str)> {
    let q = q.trim().to_lowercase();
    COMMANDS
        .iter()
        .copied()
        .filter(|(c, _, _)| piece || c.anywhere())
        .filter(|(_, name, hint)| {
            q.is_empty()
                || q.split_whitespace()
                    .all(|w| name.to_lowercase().contains(w) || hint.to_lowercase().contains(w))
        })
        .collect()
}

impl App {
    fn run(&mut self, c: Cmd) {
        match c {
            Cmd::Home => self.leave_for(Leave::Home),
            Cmd::NewPiece => self.new_open = true,
            Cmd::Open => self.open(),
            Cmd::Save => self.save(),
            Cmd::SaveAs => self.save_as(),
            Cmd::Rename => self.ask_name(),
            Cmd::ShowInFolder => self.show_in_folder(),
            Cmd::Discarded => self.show_discarded(),
            Cmd::Undo => self.engine.send(Msg::Undo),
            Cmd::Redo => self.engine.send(Msg::Redo),
            Cmd::Export => self.export_sheets(),
            Cmd::Stack => self.show_view(View::Stack),
            Cmd::Exploded => self.show_view(View::Exploded),
            Cmd::Sheets => self.show_view(View::Sheets),
            Cmd::CutIt => self.show_view(View::CutIt),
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
    }

    /// Shows `view` on the canvas; the piece's own views leave the Export
    /// panel, which is about its files.
    fn show_view(&mut self, view: View) {
        if matches!(view, View::Stack | View::Exploded) && self.workspace == Workspace::Export {
            self.workspace = Workspace::Design;
        }
        self.view = view;
    }

    pub(super) fn palette_window(&mut self, ctx: &egui::Context) {
        if !self.palette_open {
            return;
        }
        let found = find(&self.palette, self.screen == Screen::Editor);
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
                    if let Some(k) = c.keys() {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.weak(ui.ctx().format_shortcut(&k))
                        });
                    }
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
            self.run(c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_narrows_the_commands() {
        assert_eq!(find("", true).len(), COMMANDS.len());
        let cut: Vec<Cmd> = find("cut", true).iter().map(|c| c.0).collect();
        assert!(cut.contains(&Cmd::CutIt) && cut.contains(&Cmd::Results));
        assert_eq!(find("view sheets", true)[0].0, Cmd::Sheets);
        assert!(find("zebra", true).is_empty());
    }

    #[test]
    fn home_offers_only_what_works_without_a_piece() {
        let home: Vec<Cmd> = find("", false).iter().map(|c| c.0).collect();
        assert!(home.contains(&Cmd::NewPiece) && home.contains(&Cmd::Open));
        for c in [Cmd::Save, Cmd::Undo, Cmd::Export, Cmd::Stack, Cmd::Home] {
            assert!(!home.contains(&c), "{c:?}");
        }
    }
}
