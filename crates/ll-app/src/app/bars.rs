//! The bars above and below the open piece (UI_DESIGN §3.2): where you are,
//! what it's called and whether it's saved; the three workspaces; undo and
//! redo; and at the bottom, what the checks found.

use super::rail::Side;
use super::window::Window;
use super::{App, View, Workspace, document, keys};
use crate::controls;
use crate::controls::{Controls, IconButton, Tone};
use crate::icon::Icon;
use crate::theme::{self, colors};
use eframe::egui;
use egui::{Align, Button, Layout, Rect, RichText, UiBuilder, vec2};
use ll_engine::key::Lod;
use ll_model::issue::Severity;
use ll_model::words::count;

/// The left panel's workspaces: what each is for.
pub(super) const WORKSPACES: [(Workspace, Icon, &str, &str); 3] = [
    (
        Workspace::Design,
        Icon::PENCIL_SIMPLE,
        "Design",
        "the piece and its wood",
    ),
    (
        Workspace::Make,
        Icon::HAMMER,
        "Make",
        "what's added to build it: frame, holding, lights, printed parts, finish",
    ),
    (
        Workspace::Export,
        Icon::EXPORT,
        "Export",
        "the files for the laser and the printer",
    ),
];

impl App {
    /// The piece's name (click to rename it), whether it's saved, and Save.
    fn title_row(&mut self, ui: &mut egui::Ui, room: f32) {
        let title = self.title();
        let resp = ui
            .scope(|ui| {
                ui.set_max_width(room.max(48.0));
                let name = RichText::new(&title).heading();
                ui.add(Button::new(name).truncate().frame_when_inactive(false))
            })
            .inner;
        if resp
            .on_hover_text(format!("{title}\nClick to rename it"))
            .clicked()
        {
            self.ask_name();
        }
        if self.work.newer {
            ui.weak("to look at only").on_hover_text(
                "Saved by a newer LL Studio: update LL Studio to change, save or export it",
            );
            return;
        }
        let unsaved = self.unsaved();
        if ui
            .add_enabled(unsaved, Button::new("Save"))
            .on_hover_text(keys::save_words(ui.ctx()))
            .on_disabled_hover_text("Everything is saved")
            .clicked()
        {
            self.save();
        }
        // In a space of its own, so the buttons after it never move.
        let (state, more) = match self.work.restored {
            Some(at) => {
                let when = document::ago(at);
                (
                    "restored",
                    format!("Autosaved {when}, and brought back. It isn't saved yet"),
                )
            }
            None if unsaved => ("unsaved", "There are changes to save".to_owned()),
            None => ("", String::new()),
        };
        let size = vec2(60.0, ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_size(size);
            if !state.is_empty() {
                ui.weak(state).on_hover_text(more);
            }
        });
    }

    pub(super) fn top_bar(&mut self, ui: &mut egui::Ui) {
        let bar = ui.available_rect_before_wrap();
        // The workspaces keep to the middle, whatever the piece is called.
        let wide = bar.width() > 980.0;
        let mid = match (self.folded(Side::Left), wide) {
            (true, _) => 0.0,
            (_, true) => 306.0,
            _ => 214.0,
        };
        let mid = vec2(mid, 30.0);
        let tools = 5.0 * 30.0 + 16.0;
        let row = |ui: &mut egui::Ui, rect: Rect, layout: Layout| {
            ui.new_child(UiBuilder::new().max_rect(rect).layout(layout))
        };
        let high = 32.0;
        let bar = Rect::from_min_size(bar.min, vec2(bar.width(), high));
        ui.advance_cursor_after_rect(bar);

        let mut left = row(ui, bar, Layout::left_to_right(Align::Center));
        if left
            .add(IconButton::new(Icon::HOUSE, "Home"))
            .on_hover_text(keys::with(
                left.ctx(),
                "Home: close this piece",
                &keys::CLOSE,
            ))
            .clicked()
        {
            self.leave_for(document::Leave::Home);
        }
        self.project_menu(&mut left);
        // Between the menu and the workspaces: the name, Save and the state.
        let used = left.min_rect().right() - bar.left();
        let most = bar.right() - tools - mid.x - 12.0;
        let least = if self.folded(Side::Left) {
            most
        } else {
            bar.center().x - mid.x / 2.0
        };
        let room = least.min(most) - bar.left() - used - 156.0;
        self.title_row(&mut left, room);
        let used = left.min_rect().right();

        let at = least.max(used + 8.0).min(most.max(used + 8.0));
        let middle = Rect::from_min_size(egui::pos2(at, bar.top()), vec2(mid.x + 40.0, high));
        let mut middle = row(ui, middle, Layout::left_to_right(Align::Center));
        // In a narrow window they're on the left strip.
        if !self.folded(Side::Left) {
            // With the panels put away none of them is open, and each brings
            // them back.
            let mut w = (!self.alone).then_some(self.workspace);
            let all = WORKSPACES
                .map(|(w, icon, name, about)| (Some(w), wide.then_some(icon), name, about));
            if middle.choose(&mut w, &all)
                && let Some(w) = w
            {
                self.show_workspace(w);
            }
        }

        let mut right = row(ui, bar, Layout::right_to_left(Align::Center));
        self.tools(&mut right);
    }

    /// Right to left: what every screen has in its top right corner.
    pub(super) fn app_buttons(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.x = 4.0;
        let prefs = keys::with(ui.ctx(), "Preferences", &keys::PREFS);
        let find = keys::with(ui.ctx(), "Find a command", &keys::PALETTE);
        if ui
            .add(IconButton::new(Icon::GEAR_SIX, "Preferences"))
            .on_hover_text(prefs)
            .clicked()
        {
            self.open_window(Window::Preferences);
        }
        if ui
            .add(IconButton::new(Icon::MAGNIFYING_GLASS, "Find a command"))
            .on_hover_text(find)
            .clicked()
        {
            self.open_palette();
        }
    }

    /// Right to left: Preferences, the commands, Redo and Undo.
    fn tools(&mut self, ui: &mut egui::Ui) {
        self.app_buttons(ui);
        let (undo, redo) = keys::undo_words(ui.ctx());
        ui.separator();
        let (back, forth) = self.now.depth();
        if ui
            .add_enabled(forth > 0, IconButton::new(Icon::ARROW_U_UP_RIGHT, "Redo"))
            .on_hover_text(redo)
            .on_disabled_hover_text("Nothing to redo")
            .clicked()
        {
            self.redo();
        }
        if ui
            .add_enabled(back > 0, IconButton::new(Icon::ARROW_U_UP_LEFT, "Undo"))
            .on_hover_text(undo)
            .on_disabled_hover_text("Nothing to undo")
            .clicked()
        {
            self.undo();
        }
    }

    pub(super) fn status_bar(&mut self, ui: &mut egui::Ui) {
        let c = colors(ui);
        let (mut errs, mut notes, mut hidden, mut solid) = (0, 0, 0, 0);
        let mut done = false;
        if let Some((r, lod, e)) = &self.eval {
            for issue in &e.issues {
                match issue.finding.code.severity() {
                    Severity::Hard => errs += 1,
                    Severity::Advisory if self.doc.acks.contains_key(&issue.id) => {}
                    Severity::Advisory => notes += 1,
                    Severity::Info => hidden += 1,
                }
            }
            solid = e
                .layers
                .iter()
                .map(|l| l.geom.layer().filled.len())
                .sum::<usize>();
            done = *r == self.rev && *lod == Lod::Full;
        }
        let share = self.through_share();
        ui.horizontal(|ui| {
            ui.set_min_height(26.0);
            // What the checks found: the worst first.
            let mut found = Vec::new();
            if errs > 0 {
                found.push((Tone::Error, count(errs, "error")));
            }
            if notes > 0 {
                found.push((Tone::Warning, count(notes, "note")));
            }
            if found.is_empty() {
                found.push((Tone::Ok, "No errors or notes".to_owned()));
            }
            if hidden > 0 {
                let show = if hidden == 1 { "shows" } else { "show" };
                let words = format!("{} hardly {show}", count(hidden, "layer"));
                found.push((Tone::Info, words));
            }
            let mut about = "Show the checks (right, under the layers)".to_owned();
            if solid > 0 {
                let openings = count(solid, "opening");
                about.push_str(&format!("\n{openings} too small to cut, left solid"));
            }
            for (tone, words) in found {
                let icon = tone.icon().colored(tone.color(c), controls::BESIDE);
                let r = ui.add(Button::new((icon, words)).frame_when_inactive(false));
                if r.on_hover_text(&about).clicked() {
                    self.show_checks();
                }
            }
            ui.label(theme::small(if done { "Checked" } else { "Checking…" }, ui))
                .on_hover_text("Every change is checked against what your laser and wood can hold");
            if let Some(share) = share {
                ui.separator();
                let words = format!("Light through {:.0}%", share * 100.0);
                if share < ll_engine::backlit::DARK_SHARE {
                    ui.colored_label(c.warning, words)
                        .on_hover_text("Under 5% of the window lets light straight through every layer: lit from behind, it will look dark. Use larger openings toward the back, or fewer layers");
                } else {
                    ui.label(words).on_hover_text(
                        "The share of the window where light passes straight through every layer",
                    );
                }
            }
        });
    }

    /// Brings what the checks found into view.
    pub(super) fn show_checks(&mut self) {
        self.checks_focus = true;
        self.unfold(Side::Right);
    }

    /// Switches to a workspace with its settings in view.
    pub(super) fn show_workspace(&mut self, w: Workspace) {
        self.go_to(w);
        self.unfold(Side::Left);
    }

    /// Switches the left panel, and the canvas with it: Export shows the
    /// sheets, and back from it, the stack.
    pub(super) fn go_to(&mut self, w: Workspace) {
        let was = std::mem::replace(&mut self.workspace, w);
        if w == was {
            return;
        }
        self.alone = false;
        if self.view == View::Variations {
            self.close_variations();
        }
        let files = matches!(self.view, View::Sheets | View::CutIt);
        if w == Workspace::Export && !files {
            self.view = View::Sheets;
        } else if was == Workspace::Export && files {
            self.view = View::Stack;
        }
    }
}
