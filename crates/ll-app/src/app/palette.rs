//! The command palette (UI_DESIGN §2, §5): Ctrl K, type to filter, the
//! arrows to choose, Enter to run it, Esc to close. Every command is also a
//! button somewhere; the palette is the fast way, not the only one.

use super::document::Leave;
use super::keys;
use super::tools::Tool;
use super::window::Window;
use super::{App, Screen, View, Workspace};
use crate::controls::Controls;
use crate::controls::keys_of;
use crate::theme::{self, colors};
use eframe::egui;
use egui::{
    Align2, Frame, Id, Key, KeyboardShortcut, Margin, Modal, Modifiers, Role, ScrollArea, Sense,
    TextEdit, TextStyle, Ui, WidgetInfo, pos2, vec2,
};

/// What a palette entry does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Cmd {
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
    Shuffle,
    Variations,
    Design,
    Make,
    Files,
    Export,
    Stack,
    Exploded,
    Sheets,
    Solid,
    CutIt,
    ZoomIn,
    ZoomOut,
    Fit,
    Results,
    /// The panels, away or back.
    Panels,
    Keys,
    Preferences,
    SaveTestFile,
    FirstCut,
    Setup,
    StreetMap,
    Import,
    Tool(Tool),
    /// A theme, by its saved name.
    Theme(&'static str),
    /// The interface: larger, smaller, or its own size.
    Size(i32),
}

impl Cmd {
    /// Its keys, if it has any.
    pub(super) fn keys(self) -> Option<KeyboardShortcut> {
        match self {
            Cmd::Home => Some(keys::CLOSE),
            Cmd::NewPiece => Some(keys::NEW),
            Cmd::Open => Some(keys::OPEN),
            Cmd::Save => Some(keys::SAVE),
            Cmd::SaveAs => Some(keys::SAVE_AS),
            Cmd::Undo => Some(keys::UNDO),
            Cmd::Redo => Some(keys::REDO),
            Cmd::Shuffle => Some(keys::SHUFFLE),
            Cmd::Variations => Some(keys::VARIATIONS),
            Cmd::Exploded => Some(keys::EXPLODED),
            Cmd::Solid => Some(keys::SOLID),
            Cmd::Panels => Some(keys::ALONE),
            Cmd::Keys => Some(keys::KEYS),
            Cmd::Files => Some(keys::EXPORT),
            Cmd::ZoomIn => Some(keys::ZOOM_IN[0]),
            Cmd::ZoomOut => Some(keys::ZOOM_OUT),
            Cmd::Fit => Some(keys::FIT),
            Cmd::Preferences => Some(keys::PREFS),
            Cmd::Size(1) => Some(keys::LARGER[0]),
            Cmd::Size(-1) => Some(keys::SMALLER),
            Cmd::Size(_) => Some(keys::FULL_SIZE),
            _ => None,
        }
    }

    /// Whether it's to be had on `screen`: some need a piece, or something
    /// on the canvas.
    fn on(self, screen: Screen) -> bool {
        match self {
            Cmd::NewPiece
            | Cmd::Open
            | Cmd::Discarded
            | Cmd::Results
            | Cmd::Keys
            | Cmd::Preferences
            | Cmd::SaveTestFile
            | Cmd::FirstCut
            | Cmd::Setup
            | Cmd::StreetMap
            | Cmd::Import
            | Cmd::Theme(_)
            | Cmd::Size(_) => true,
            Cmd::Tool(t) => screen != Screen::Tool(t),
            Cmd::Home | Cmd::ZoomIn | Cmd::ZoomOut | Cmd::Fit => screen != Screen::Home,
            _ => screen == Screen::Editor,
        }
    }
}

/// The commands: what they do, their names and a word more.
pub(super) const COMMANDS: [(Cmd, &str, &str); 45] = [
    (Cmd::NewPiece, "New piece…", ""),
    (Cmd::Open, "Open…", "a project"),
    (Cmd::Save, "Save", "the project"),
    (Cmd::SaveAs, "Save as…", "under another name"),
    (Cmd::Rename, "Rename…", "the project"),
    (Cmd::ShowInFolder, "Show in folder", "the project's file"),
    (Cmd::Home, "Home", "close this"),
    (Cmd::Undo, "Undo", ""),
    (Cmd::Redo, "Redo", ""),
    (
        Cmd::Shuffle,
        "Shuffle",
        "another draw of the pattern's unlocked parts",
    ),
    (
        Cmd::Variations,
        "Variations",
        "eight other draws side by side, and earlier ones",
    ),
    (
        Cmd::Export,
        "Export sheets",
        "the cut files and the assembly sheet",
    ),
    (Cmd::Design, "Go to Design", "the piece and its wood"),
    (
        Cmd::Make,
        "Go to Make",
        "frame, holding, lights, printed parts",
    ),
    (Cmd::Files, "Go to Export", "the files' settings"),
    (Cmd::Stack, "View: Stack", "the layers from the front"),
    (Cmd::Exploded, "View: Exploded", "every layer side by side"),
    (Cmd::Sheets, "View: Sheets", "the sheets as they'll be cut"),
    (Cmd::Solid, "View: 3D", "the piece put together"),
    (
        Cmd::CutIt,
        "View: Cut it",
        "settings and steps at the laser",
    ),
    (Cmd::ZoomIn, "Zoom in", ""),
    (Cmd::ZoomOut, "Zoom out", ""),
    (Cmd::Fit, "Fit the whole piece", ""),
    (
        Cmd::Panels,
        "Hide or show the panels",
        "for more of the piece",
    ),
    (Cmd::Tool(Tool::Sign), "Name sign", "words on a plate"),
    (Cmd::Tool(Tool::StarMap), "Star map", "a night's sky"),
    (
        Cmd::Tool(Tool::SoundWave),
        "Sound wave",
        "a recording as bars",
    ),
    (Cmd::Tool(Tool::Inlay), "Inlay", "a motif in another wood"),
    (
        Cmd::Tool(Tool::Lamp),
        "Lamp shade",
        "bent from slotted panels",
    ),
    (
        Cmd::Tool(Tool::Tiles),
        "Tile panel",
        "tiles that never repeat, or a puzzle",
    ),
    (
        Cmd::StreetMap,
        "Street map…",
        "from an OpenStreetMap export",
    ),
    (Cmd::Import, "Import layers…", "from your own drawing"),
    (
        Cmd::Results,
        "Enter test-cut results",
        "for the current wood",
    ),
    (Cmd::SaveTestFile, "Save test file", "the mini test cut"),
    (
        Cmd::FirstCut,
        "Your first cut",
        "test cut, a small piece, the real thing",
    ),
    (
        Cmd::Discarded,
        "Recover discarded work…",
        "from the last 7 days",
    ),
    (
        Cmd::Preferences,
        "Preferences",
        "look, folder, laser software, printer, timing",
    ),
    (Cmd::Keys, "Keyboard shortcuts", "all of them"),
    (Cmd::Theme("dark"), "Theme: Dark", ""),
    (Cmd::Theme("light"), "Theme: Light", ""),
    (Cmd::Theme("system"), "Theme: Like the computer", ""),
    (Cmd::Size(1), "Interface: Larger", ""),
    (Cmd::Size(-1), "Interface: Smaller", ""),
    (Cmd::Size(0), "Interface: Its own size", ""),
    (Cmd::Setup, "Run setup again", "the first questions"),
];

/// The commands to be had on `screen` that match `q`: every word of it in
/// the name or the hint. First the one that's called just that ("sheets"
/// shows the sheets, and doesn't export them), then those with a word of
/// their name starting so.
fn find(q: &str, screen: Screen) -> Vec<(Cmd, &'static str, &'static str)> {
    let q = q.trim().to_lowercase();
    let words: Vec<&str> = q.split_whitespace().collect();
    let mut found: Vec<_> = COMMANDS
        .iter()
        .copied()
        .filter(|(c, _, _)| c.on(screen))
        .filter_map(|c| {
            let (name, hint) = (c.1.to_lowercase(), c.2.to_lowercase());
            let starts = |w: &&str| name.split(' ').any(|n| n.starts_with(w));
            let all = words.iter().all(|w| name.contains(w) || hint.contains(w));
            let called = name.split_once(": ").map_or(&*name, |(_, own)| own);
            let rank = if called == q {
                0
            } else if words.iter().all(starts) {
                1
            } else {
                2
            };
            all.then_some((rank, c))
        })
        .collect();
    found.sort_by_key(|f| f.0);
    found.into_iter().map(|f| f.1).collect()
}

impl App {
    fn run(&mut self, c: Cmd) {
        match c {
            Cmd::Home => self.leave_for(Leave::Home),
            Cmd::NewPiece => self.open_window(Window::NewPiece),
            Cmd::Open => self.open(),
            Cmd::Save => self.save(),
            Cmd::SaveAs => self.save_as(),
            Cmd::Rename => self.ask_name(),
            Cmd::ShowInFolder => self.show_in_folder(),
            Cmd::Discarded => self.show_discarded(),
            Cmd::Undo => self.undo(),
            Cmd::Redo => self.redo(),
            Cmd::Shuffle => self.shuffle(),
            Cmd::Variations => self.toggle_variations(),
            Cmd::Export => self.export_sheets(),
            Cmd::Stack => self.show_view(View::Stack),
            Cmd::Exploded => self.show_view(View::Exploded),
            Cmd::Sheets => self.show_view(View::Sheets),
            Cmd::Solid => self.show_view(View::Render3D),
            Cmd::CutIt => self.show_view(View::CutIt),
            Cmd::Design => self.show_workspace(Workspace::Design),
            Cmd::Make => self.show_workspace(Workspace::Make),
            Cmd::Files => self.show_workspace(Workspace::Export),
            Cmd::ZoomIn => self.zoom_by(1.25),
            Cmd::ZoomOut => self.zoom_by(0.8),
            Cmd::Fit => self.zoom_fit(),
            Cmd::Results => self.enter_results(self.wood_at_hand()),
            Cmd::Panels => self.toggle_panels(),
            Cmd::Keys => self.open_window(Window::Keys),
            Cmd::Preferences => self.open_window(Window::Preferences),
            Cmd::StreetMap => self.open_window(Window::StreetMap),
            Cmd::Import => self.open_window(Window::Import),
            Cmd::Tool(t) => self.leave_for(Leave::Tool(t)),
            Cmd::Theme(id) => self.set_theme(id),
            Cmd::Size(step) => self.resize_interface(step),
            Cmd::SaveTestFile => self.save_test_file(),
            Cmd::FirstCut => self.show_first_cut(),
            Cmd::Setup => self.first_run_step = 1,
        }
    }

    /// Shows `view` on the canvas; the piece's own views leave the Export
    /// panel, which is about its files.
    pub(super) fn show_view(&mut self, view: View) {
        if matches!(view, View::Stack | View::Exploded) && self.workspace == Workspace::Export {
            self.workspace = Workspace::Design;
        }
        self.view = view;
    }

    /// Opens the palette, empty.
    pub(super) fn open_palette(&mut self) {
        self.palette_open = true;
        self.palette.clear();
        self.palette_at = 0;
    }

    pub(super) fn show_palette(&mut self) {
        if !self.palette_open {
            return;
        }
        let ctx = self.ctx.clone();
        let id = Id::unique("palette");
        let screen = ctx.content_rect();
        // Near the top: the list grows and shrinks downwards.
        let top = (screen.height() * 0.12).min(110.0);
        let style = ctx.global_style();
        let modal = Modal::new(id)
            .area(Modal::default_area(id).anchor(Align2::CENTER_TOP, vec2(0.0, top)))
            .frame(Frame::window(&style).inner_margin(Margin::same(8)))
            .show(&ctx, |ui| {
                ui.set_width(520.0_f32.min(screen.width() - 40.0));
                // Not last frame's height, which the list would be held to.
                ui.set_max_height(screen.height());
                self.commands(ui, (screen.height() - 2.0 * top - 80.0).max(120.0))
            });
        if modal.should_close() {
            self.palette_open = false;
        }
        if let Some(c) = modal.inner {
            self.palette_open = false;
            self.run(c);
        }
    }

    /// The box to type in and what matches, `tall` at most; the one that's
    /// picked.
    fn commands(&mut self, ui: &mut Ui, tall: f32) -> Option<Cmd> {
        let step = |ui: &Ui, k| ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        let (up, down) = (step(ui, Key::ArrowUp), step(ui, Key::ArrowDown));
        let e = TextEdit::singleline(&mut self.palette)
            .hint_text("Type to find a command")
            .margin(Margin::symmetric(8, 6))
            .desired_width(f32::INFINITY);
        let edit = ui.field(e);
        edit.request_focus();
        ui.ctx()
            .accesskit_node_builder(edit.id, |n| n.set_label("Command"));
        if edit.changed() {
            self.palette_at = 0;
        }
        let found = find(&self.palette, self.screen);
        if found.is_empty() {
            ui.add_space(4.0);
            ui.weak("No command matches.");
            return None;
        }
        let last = found.len() - 1;
        if down {
            self.palette_at += 1;
        } else if up {
            self.palette_at = self.palette_at.checked_sub(1).unwrap_or(last);
        }
        if self.palette_at > last {
            self.palette_at = if down { 0 } else { last };
        }
        let mut pick = ui
            .input(|i| i.key_pressed(Key::Enter))
            .then(|| found[self.palette_at].0);
        ui.add_space(4.0);
        ScrollArea::vertical()
            .max_height(tall)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let moved = ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
                for (k, (c, name, hint)) in found.iter().enumerate() {
                    let r = row(ui, k == self.palette_at, name, hint, c.keys());
                    if moved && r.hovered() {
                        self.palette_at = k;
                    }
                    if (up || down) && k == self.palette_at {
                        r.scroll_to_me(None);
                    }
                    if r.clicked() {
                        pick = Some(*c);
                    }
                }
            });
        pick
    }
}

/// A command's row: its name, a word more, and its keys at the end.
fn row(
    ui: &mut Ui,
    on: bool,
    name: &str,
    hint: &str,
    keys: Option<KeyboardShortcut>,
) -> egui::Response {
    let size = vec2(ui.available_width(), 30.0);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), on, name));
    if !ui.is_rect_visible(rect) {
        return r;
    }
    let c = colors(ui);
    let (ink, weak) = if on {
        (
            c.on_selection,
            theme::over(c.selection, c.on_selection, 0.8),
        )
    } else {
        (c.text, c.secondary)
    };
    let p = ui.painter();
    if on {
        p.rect_filled(rect, 6.0, c.selection);
    }
    let (body, small) = (
        TextStyle::Body.resolve(ui.style()),
        TextStyle::Small.resolve(ui.style()),
    );
    let y = rect.center().y;
    let left = pos2(rect.left() + 10.0, y);
    let after = p.text(left, Align2::LEFT_CENTER, name, body, ink).right();
    let mut end = rect.right() - 10.0;
    if let Some(k) = keys {
        let words = keys_of(ui.ctx(), &k);
        let right = pos2(end, y);
        let at = p.text(right, Align2::RIGHT_CENTER, words, small.clone(), weak);
        end = at.left() - 10.0;
    }
    let room = egui::Rect::from_x_y_ranges(after..=end, rect.y_range());
    let left = pos2(after + 10.0, y);
    p.with_clip_rect(room.intersect(ui.clip_rect())).text(
        left,
        Align2::LEFT_CENTER,
        hint,
        small,
        weak,
    );
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_narrows_the_commands() {
        let on = Screen::Editor;
        assert_eq!(find("", on).len(), COMMANDS.len());
        let cut: Vec<Cmd> = find("cut", on).iter().map(|c| c.0).collect();
        assert!(cut.contains(&Cmd::CutIt) && cut.contains(&Cmd::Results));
        assert_eq!(find("view sheets", on)[0].0, Cmd::Sheets);
        assert_eq!(find("sheets", on)[0].0, Cmd::Sheets);
        assert_eq!(find("Cut it", on)[0].0, Cmd::CutIt);
        // What it's called before what's said about it.
        assert_eq!(find("export", on)[0].0, Cmd::Export);
        assert_eq!(find("home", on)[0].0, Cmd::Home);
        assert!(find("zebra", on).is_empty());
    }

    #[test]
    fn a_screen_offers_only_what_works_there() {
        let on = |s| -> Vec<Cmd> { find("", s).iter().map(|c| c.0).collect() };
        let home = on(Screen::Home);
        for t in Tool::ALL {
            assert!(home.contains(&Cmd::Tool(t)), "{t:?}");
        }
        assert!(home.contains(&Cmd::NewPiece) && home.contains(&Cmd::Open));
        for c in [Cmd::Save, Cmd::Undo, Cmd::Export, Cmd::Stack, Cmd::Home] {
            assert!(!home.contains(&c), "{c:?}");
        }
        let sign = on(Screen::Tool(Tool::Sign));
        assert!(sign.contains(&Cmd::Home) && sign.contains(&Cmd::Fit));
        assert!(!sign.contains(&Cmd::Save) && !sign.contains(&Cmd::Tool(Tool::Sign)));
    }

    #[test]
    fn the_arrows_choose_and_enter_runs_it() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;
        let mut h = Harness::builder()
            .with_size(vec2(1440.0, 900.0))
            .build_eframe(|cc| App::new(&cc.egui_ctx));
        h.run_steps(2);
        h.key_press_modifiers(Modifiers::COMMAND, Key::K);
        h.run_steps(3);
        h.get_by_label("Command").type_text("theme");
        h.run_steps(3);
        // Dark, Light, Like the computer; and round to the first again.
        for _ in 0..4 {
            h.key_press(Key::ArrowDown);
            h.run_steps(1);
        }
        h.key_press(Key::Enter);
        h.run_steps(3);
        assert!(!h.state().palette_open);
        assert_eq!(h.state().shell.theme.as_deref(), Some("light"));
        h.key_press_modifiers(Modifiers::COMMAND, Key::K);
        h.run_steps(3);
        h.key_press(Key::Escape);
        h.run_steps(3);
        assert!(!h.state().palette_open);
    }
}
