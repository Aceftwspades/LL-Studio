//! The open piece as a document (UI_DESIGN §3.2, §3.9, §4.9): what it's
//! called, its file, saving and opening, and asking before work that isn't
//! saved is left.
//!
//! - **One way in.** Whatever opens a piece (New piece, a sample, a file, a
//!   drawing, a street map, recovered work) hands an [`Opening`] to
//!   [`App::open_piece`].
//! - **One way out.** Going Home, opening something else and closing the
//!   window all go through [`App::leave_for`]: with changes to save it asks
//!   first, and it only goes once they *are* saved.
//! - **A piece's file is its own.** Save writes back to the file it came
//!   from; a piece without one asks where, and no other project is ever
//!   replaced without asking. A saved piece is called what its file is.
//! - **Nothing is lost by quitting.** Work that isn't saved is autosaved
//!   every minute and when the window goes, and offered at the next start;
//!   what's turned down with "Don't save" can be brought back for 7 days.

use super::notices::Do;
use super::preview::Worked;
use super::tools::Tool;
use super::window::{Window, choice, dialog, dialog_that_stays};
use super::{App, Screen, Style, View, Workspace};
use crate::controls::{Controls, Primary, Tone, keys_of};
use crate::dialogs::{self, Ask};
use crate::engine::Engine;
use crate::io::{self, ProjectFile, SaveError, Sources};
use eframe::egui;
use egui::{Key, KeyboardShortcut, Modifiers, TextEdit, ViewportCommand};
use ll_engine::coordinator::Msg;
use ll_engine::document::Timeline;
use ll_io::recovery::Recoverable;
use ll_model::edit::Edit;
use ll_model::format::Readability;
use ll_model::issue::IssueId;
use ll_model::project::{Ack, Document, Project};
use ll_model::recipe::Recipe;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What's kept about the open piece beside its document.
#[derive(Default)]
pub(super) struct Work {
    /// Its file, once it has one.
    file: Option<ProjectFile>,
    /// The project and the checks accepted, as they were last saved.
    saved: Option<(Arc<Project>, BTreeMap<IssueId, Ack>)>,
    /// Files imported into the project.
    sources: Sources,
    /// From a newer LL Studio: to look at only.
    pub(super) newer: bool,
    /// It's recovered work, autosaved at this time and not saved since.
    pub(super) restored: Option<u64>,
    /// Where the save on its way goes, and whether it may replace what's
    /// there.
    save_to: Option<(PathBuf, bool)>,
    /// Where to go once it's saved.
    then: Option<Leave>,
    /// It has been: go there.
    ready: Option<Leave>,
    /// The question being asked.
    pub(super) asking: Option<Asking>,
    /// The question is new this frame.
    fresh: bool,
    /// Export was pressed while the checks were still running: it goes on
    /// by itself once they're done.
    pub(super) export_waits: bool,
    /// The document as it was when the export on its way was asked for.
    pub(super) exporting: Option<Arc<Document>>,
}

/// A piece about to be opened.
pub(super) struct Opening {
    doc: Document,
    file: Option<ProjectFile>,
    sources: Sources,
    /// There's nothing to save yet: it's as its file has it, or a sample.
    clean: bool,
    /// From a newer LL Studio: to look at only.
    newer: bool,
    /// Recovered work: its autosave folder, if it's still there, and when
    /// it was autosaved.
    restored: Option<(Option<String>, u64)>,
    /// What to say once it's open.
    message: Option<String>,
    /// The engine it was made with, if it's to go on with that.
    worked: Option<Worked>,
}

impl Opening {
    /// A piece just made: it isn't saved yet.
    pub(super) fn made(doc: Document) -> Self {
        Self {
            doc,
            file: None,
            sources: Sources::new(),
            clean: false,
            newer: false,
            restored: None,
            message: None,
            worked: None,
        }
    }

    /// A sample: there's nothing to save until it's changed.
    pub(super) fn sample(doc: Document) -> Self {
        Self {
            clean: true,
            ..Self::made(doc)
        }
    }

    /// Goes on with the engine that has it worked out already.
    pub(super) fn worked_out(mut self, by: Worked) -> Self {
        self.worked = Some(by);
        self
    }

    /// Says `message` once it's open.
    pub(super) fn saying(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }

    /// The project in the file at `path`.
    fn read(path: &Path) -> Result<Self, String> {
        let (loaded, file) = io::open_project(path)?;
        let newer = loaded.readability == Readability::NewerReadOnly;
        Ok(Self {
            file: Some(file),
            sources: loaded.sources,
            clean: true,
            newer,
            message: newer.then(|| {
                "This project was saved by a newer LL Studio: you can look at it, and update LL Studio to change, save or export it.".to_owned()
            }),
            ..Self::made(loaded.document)
        })
    }
}

/// Where the window goes once the open piece is let go of.
pub(super) enum Leave {
    /// Home.
    Home,
    /// To one of Home's tools.
    Tool(Tool),
    /// Out: the window closes.
    Quit,
    /// To a project file.
    File(PathBuf),
    /// To another piece.
    Piece(Box<Opening>),
}

/// The question the window is waiting on.
pub(super) enum Asking {
    /// Save the changes before leaving?
    Leave(Leave),
    /// The name and folder to save under (without a system dialog).
    SaveAs {
        /// The name.
        name: String,
        /// The folder.
        folder: String,
    },
    /// Replace the project already at this path?
    Replace(PathBuf),
    /// The piece's file was changed by something else: replace it?
    Changed(PathBuf),
    /// It couldn't be saved, and why.
    NotSaved(String),
    /// The path of a project to open (without a system dialog).
    Open(String),
    /// A new name for the open piece or, on Home, for the project at `of`.
    Rename {
        /// The project's file (none: the open piece).
        of: Option<PathBuf>,
        /// The name.
        name: String,
        /// Why the last one wasn't taken.
        why: String,
    },
    /// Work turned down in the last 7 days.
    Discarded(Vec<Recoverable>),
}

/// What a path chosen in a system dialog is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Want {
    /// A project to open.
    Open,
    /// Where to save the project.
    SaveAs,
    /// The LL Studio folder.
    Folder,
    /// New piece's photo.
    Photo,
    /// New piece's shape.
    Shape,
    /// The names for an ornament set.
    Names,
    /// The inlay's motif.
    Motif,
    /// The sound wave's recording.
    Sound,
    /// The drawing to import.
    Drawing,
    /// The street map's export.
    Map,
    /// The star map's catalogue.
    Stars,
}

impl Want {
    /// The dialog's title, and what it asks for.
    fn ask(self, name: &str) -> (&'static str, Ask) {
        const PROJECT: &str = "LL Studio project";
        match self {
            Want::Open => ("Open a project", Ask::Open(PROJECT, &[io::PROJECT])),
            Want::SaveAs => ("Save as", Ask::Save(PROJECT, io::PROJECT, name.to_owned())),
            Want::Folder => ("Choose the LL Studio folder", Ask::Folder),
            Want::Photo => (
                "Choose a photo",
                Ask::Open("Photo", &["jpg", "jpeg", "png"]),
            ),
            Want::Shape => ("Choose a shape", Ask::Open("SVG drawing", &["svg"])),
            Want::Motif => ("Choose a motif", Ask::Open("SVG drawing", &["svg"])),
            Want::Drawing => (
                "Choose your drawing",
                Ask::OpenMany("SVG drawing", &["svg"]),
            ),
            Want::Names => (
                "Choose the names",
                Ask::Open("Names (CSV)", &["csv", "txt"]),
            ),
            Want::Sound => (
                "Choose a recording",
                Ask::Open(
                    "Recording",
                    &["m4a", "mp3", "wav", "aac", "mp4", "ogg", "opus"],
                ),
            ),
            Want::Map => (
                "Choose a map export",
                Ask::Open("OpenStreetMap export", &["osm"]),
            ),
            // The catalogue's own file has no extension.
            Want::Stars => ("Choose the star catalogue", Ask::Open("Catalogue", &[])),
        }
    }
}

/// How long ago, or when, for people: minutes, then hours, then days.
fn age(min: u64) -> String {
    match min {
        0..=1 => "just now".to_owned(),
        2..=59 => format!("{min} min ago"),
        60..=1_439 => format!("{} h ago", min / 60),
        1_440..=2_879 => "yesterday".to_owned(),
        _ => format!("{} days ago", min / 1_440),
    }
}

/// [`age`] of what was done at `ms` (Unix time).
pub(super) fn ago(ms: u64) -> String {
    age(io::now_ms().saturating_sub(ms) / 60_000)
}

/// The keys that work anywhere in the window (UI_DESIGN §5). The palette
/// and the menus show them as this system writes them.
pub(super) mod keys {
    use super::{Key, KeyboardShortcut, Modifiers};

    const fn cmd(key: Key) -> KeyboardShortcut {
        KeyboardShortcut::new(Modifiers::COMMAND, key)
    }

    const fn shift_cmd(key: Key) -> KeyboardShortcut {
        KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), key)
    }

    pub(crate) const PALETTE: KeyboardShortcut = cmd(Key::K);
    pub(crate) const NEW: KeyboardShortcut = cmd(Key::N);
    pub(crate) const OPEN: KeyboardShortcut = cmd(Key::O);
    pub(crate) const SAVE: KeyboardShortcut = cmd(Key::S);
    pub(crate) const SAVE_AS: KeyboardShortcut = shift_cmd(Key::S);
    pub(crate) const CLOSE: KeyboardShortcut = cmd(Key::W);
    pub(crate) const EXPORT: KeyboardShortcut = cmd(Key::E);
    pub(crate) const PREFS: KeyboardShortcut = cmd(Key::Comma);
    pub(crate) const UNDO: KeyboardShortcut = cmd(Key::Z);
    pub(crate) const REDO: KeyboardShortcut = shift_cmd(Key::Z);
    /// Redo as Windows has it.
    pub(crate) const REDO_Y: KeyboardShortcut = cmd(Key::Y);
    /// The canvas closer, further and back to the whole piece. + is on =
    /// where that needs Shift.
    pub(crate) const ZOOM_IN: [KeyboardShortcut; 2] = [cmd(Key::Equals), cmd(Key::Plus)];
    pub(crate) const ZOOM_OUT: KeyboardShortcut = cmd(Key::Minus);
    pub(crate) const FIT: KeyboardShortcut = cmd(Key::Num0);

    const fn alt_cmd(key: Key) -> KeyboardShortcut {
        KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::ALT), key)
    }

    /// The whole interface larger, smaller and at its own size.
    pub(crate) const LARGER: [KeyboardShortcut; 2] = [alt_cmd(Key::Equals), alt_cmd(Key::Plus)];
    pub(crate) const SMALLER: KeyboardShortcut = alt_cmd(Key::Minus);
    pub(crate) const FULL_SIZE: KeyboardShortcut = alt_cmd(Key::Num0);
}

impl App {
    /// What the open piece is called: what its file is, once it has one.
    pub(super) fn title(&self) -> String {
        self.work
            .file
            .as_ref()
            .map_or_else(|| self.doc.project.name.clone(), |f| io::stem(&f.path))
    }

    /// Whether the open piece has changes no file has. Undoing back to what
    /// was saved leaves nothing to save.
    pub(super) fn unsaved(&self) -> bool {
        self.screen == Screen::Editor && self.differs(&self.doc)
    }

    /// Whether `doc` is something other than what was last saved.
    fn differs(&self, doc: &Document) -> bool {
        !self.work.newer
            && self
                .work
                .saved
                .as_ref()
                .is_none_or(|(p, acks)| !Arc::ptr_eq(p, &doc.project) || *acks != doc.acks)
    }

    /// From a newer LL Studio: says so and returns true, for what a file
    /// like that can't do here.
    pub(super) fn newer_only(&mut self, what: &str) -> bool {
        if self.work.newer {
            self.tell(format!(
                "This project was saved by a newer LL Studio. Update LL Studio to {what} it."
            ));
        }
        self.work.newer
    }

    // ---- In and out --------------------------------------------------

    /// Opens a piece, once the one that's open can be left.
    pub(super) fn open_piece(&mut self, o: Opening) {
        self.leave_for(Leave::Piece(Box::new(o)));
    }

    /// Opens the project at `path`, once the open piece can be left; false,
    /// with the reason said, when it can't be opened.
    pub(super) fn open_file(&mut self, path: &Path) -> bool {
        // Read it first: a file that can't be opened shouldn't cost a
        // question, or the piece that's open. It's read again on the way in,
        // since it may be this piece's own file, about to be saved.
        match Opening::read(path) {
            Ok(_) => self.leave_for(Leave::File(path.to_path_buf())),
            Err(e) => {
                self.fail(e);
                return false;
            }
        }
        true
    }

    /// Goes to `to`, asking first when the open piece has changes to save.
    pub(super) fn leave_for(&mut self, to: Leave) {
        if self.unsaved() {
            self.ask(Asking::Leave(to));
        } else {
            self.go(to);
        }
    }

    fn go(&mut self, to: Leave) {
        match to {
            Leave::Home | Leave::Tool(_) => {
                self.let_go();
                self.work = Work::default();
                self.windows.clear();
                if let Leave::Tool(t) = to {
                    self.enter_tool(t);
                } else {
                    self.projects.changed();
                    self.screen = Screen::Home;
                }
            }
            Leave::Quit => {
                self.quitting = true;
                self.ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Leave::Piece(o) => self.enter(*o),
            Leave::File(path) => match Opening::read(&path) {
                Ok(o) => {
                    self.remember(&path);
                    self.enter(o);
                }
                Err(e) => {
                    self.go(Leave::Home);
                    self.fail(e);
                }
            },
        }
    }

    /// Puts `o` in the window.
    pub(super) fn enter(&mut self, mut o: Opening) {
        let now = io::now_ms();
        if o.file.is_none() && o.restored.is_none() {
            // Its own name from the start, so that saving and exporting
            // never land on another piece's files.
            let name = io::free_title(&self.export_dir, &o.doc.project.name);
            if name != o.doc.project.name {
                Arc::make_mut(&mut o.doc.project).name = name;
            }
        }
        self.eval = None;
        if let Some(Worked { mut engine, look }) = o.worked {
            self.rev = engine.settle(o.doc.clone());
            self.engine = engine;
            // It's the same piece: what's seen of it is there at once.
            self.eval = look.map(|(lod, e)| (self.rev, lod, e));
        } else {
            self.engine = Engine::start(o.doc.clone(), &self.ctx);
            self.rev = self.engine.rev();
        }
        self.now = Timeline::at(o.doc.clone(), self.rev);
        self.through = None;
        // Every piece's revs start at 1: what's drawn is told apart by rev,
        // so none of the last piece's may stay.
        self.canvas.forget();
        self.view3d.forget();
        self.gesture = None;
        self.own_words = None;
        self.selected = o.doc.project.piece.layers.len().saturating_sub(1);
        self.hidden.clear();
        self.solo = None;
        self.last_export.clear();
        self.last_total.clear();
        self.copies = 1;
        self.names_path.clear();
        self.workspace = Workspace::Design;
        self.view = View::Stack;
        self.view_2d = View::Stack;
        self.zoom = 1.0;
        self.pan = egui::Vec2::ZERO;
        match &o.restored {
            Some((Some(id), _)) => self.claim(id, now),
            _ => self.claim_new(now),
        }
        self.work = Work {
            saved: o
                .clean
                .then(|| (Arc::clone(&o.doc.project), o.doc.acks.clone())),
            file: o.file,
            sources: o.sources,
            newer: o.newer,
            restored: o.restored.map(|(_, at)| at),
            ..Work::default()
        };
        self.doc = Arc::new(o.doc);
        self.screen = Screen::Editor;
        // The windows a piece is made in have done their work.
        self.windows.clear();
        self.exported.clear();
        if let Some(words) = o.message {
            self.tell(words);
        }
        // A look that came along was worked out for this very wood.
        let look = self.eval.take();
        self.send_profiles();
        self.eval = look;
        // A piece that's nowhere but here is autosaved from the start.
        self.autosave(&Arc::clone(&self.doc));
    }

    // ---- Saving ------------------------------------------------------

    /// Save: to the piece's own file, or Save as when it has none.
    pub(super) fn save(&mut self) {
        if self.newer_only("save") {
            return;
        }
        match &self.work.file {
            Some(f) => {
                let path = f.path.clone();
                self.save_to(path, false);
            }
            None => self.save_as(),
        }
    }

    /// Save as: asks for a name and folder.
    pub(super) fn save_as(&mut self) {
        if self.newer_only("save") {
            return;
        }
        if dialogs::SYSTEM {
            self.want = Some(Want::SaveAs);
        } else {
            let folder = self.home_folder().display().to_string();
            let name = self.free_save_name();
            self.ask(Asking::SaveAs { name, folder });
        }
    }

    /// The folder Save as and Open start in: the piece's own, or the LL
    /// Studio folder.
    fn home_folder(&self) -> PathBuf {
        self.work
            .file
            .as_ref()
            .and_then(|f| f.path.parent())
            .map_or_else(|| PathBuf::from(&self.export_dir), Path::to_path_buf)
    }

    /// The name Save as starts from: the piece's, with a number if another
    /// project has it.
    fn free_save_name(&self) -> String {
        let dir = self.home_folder();
        ll_io::names::free_name(&ll_io::names::safe_name(&self.title()), &|n| {
            io::exists(&io::project_path(&dir, n))
        })
    }

    /// Asks the engine for the document, to write to `path` when it comes:
    /// it has every change made so far. `over`: whatever is there.
    fn save_to(&mut self, path: PathBuf, over: bool) {
        self.work.save_to = Some((path, over));
        self.engine.send(Msg::Save);
    }

    /// Writes the engine's answer to Save.
    pub(super) fn write_project(&mut self, doc: &Document) {
        let Some((path, over)) = self.work.save_to.take() else {
            return;
        };
        let last = self
            .work
            .file
            .as_ref()
            .filter(|f| !over && f.path == path)
            .map(|f| f.bytes.as_slice());
        match io::save_project(&path, last, doc, &self.work.sources) {
            Ok(bytes) => {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
                self.offer(
                    format!("Saved {}", name.unwrap_or_default()),
                    Do::Show(path.clone()),
                );
                self.remember(&path);
                self.work.file = Some(ProjectFile { path, bytes });
                self.work.saved = Some((Arc::clone(&doc.project), doc.acks.clone()));
                self.work.restored = None;
                if let (Some(r), Some(h)) = (&self.recovery, &self.held) {
                    let _ignored = r.saved(h);
                }
                self.work.ready = self.work.then.take();
            }
            Err(SaveError::Changed) => self.ask(Asking::Changed(path)),
            Err(SaveError::Failed(e)) => self.ask(Asking::NotSaved(e)),
        }
    }

    /// Goes where the window was waiting to go, once the piece is saved. (It
    /// asks again if there was another change meanwhile.)
    pub(super) fn after_saving(&mut self) {
        if let Some(to) = self.work.ready.take() {
            self.leave_for(to);
        }
    }

    /// Puts `path` first in the recent projects.
    fn remember(&mut self, path: &Path) {
        self.shell.remember(path);
        io::save_shell(&self.shell);
    }

    /// The open piece's name once it's made from `recipe`, if that changes:
    /// a piece that still goes by a name it was given here is called after
    /// its style.
    pub(super) fn name_after(&self, recipe: &Recipe) -> Option<String> {
        let now = self.newest();
        let style = Style::from_id(&recipe.style)?;
        let same = now.recipe.as_ref().is_some_and(|r| r.style == recipe.style);
        if same || self.work.file.is_some() || !super::home::given(&now.name) {
            return None;
        }
        Some(io::free_title(&self.export_dir, style.name()))
    }

    /// Renames the piece: its file, once it has one, or else what it's
    /// called until it's saved.
    fn rename(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Type a name.".to_owned());
        }
        let Some(file) = self.work.file.as_mut() else {
            if name != self.doc.project.name {
                self.send_edit(Edit::Rename(name.to_owned()));
            }
            return Ok(());
        };
        let to = io::project_path(file.path.parent().unwrap_or(Path::new("")), name);
        if to != file.path {
            io::rename_project(&file.path, &to)?;
            let from = std::mem::replace(&mut file.path, to.clone());
            self.shell.forget(&from);
            self.remember(&to);
        }
        Ok(())
    }

    /// Renames a project that isn't open. It keeps its place among the
    /// recent ones.
    fn rename_file(&mut self, from: &Path, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Type a name.".to_owned());
        }
        let to = io::project_path(from.parent().unwrap_or(Path::new("")), name);
        if to != from {
            io::rename_project(from, &to)?;
            self.shell.renamed(from, &to);
            io::save_shell(&self.shell);
            self.projects.changed();
        }
        Ok(())
    }

    // ---- Autosave and recovery ----------------------------------------

    /// Writes the autosave of `doc`, unless its file already has it.
    pub(super) fn autosave(&mut self, doc: &Document) {
        let (Some(r), Some(h)) = (&self.recovery, &self.held) else {
            return;
        };
        if self.screen != Screen::Editor || !self.differs(doc) {
            return;
        }
        let mut doc = doc.clone();
        let title = self.title();
        if doc.project.name != title {
            Arc::make_mut(&mut doc.project).name = title;
        }
        let path = self
            .work
            .file
            .as_ref()
            .map(|f| f.path.display().to_string());
        let now = io::now_ms();
        if let Err(e) = r.autosave(h, &doc, &self.work.sources, path.as_deref(), now) {
            self.fail(format!("Autosaving failed: {e}"));
        }
    }

    /// Lets go of the open piece: saved, or turned down with "Don't save"
    /// (which keeps a copy for 7 days).
    fn let_go(&mut self) {
        let unsaved = self.unsaved();
        if unsaved {
            self.autosave(&Arc::clone(&self.doc));
        }
        if let (Some(r), Some(h)) = (&self.recovery, self.held.take()) {
            let _ignored = if unsaved {
                r.discard(&h.id, io::now_ms())
            } else {
                r.release(&h)
            };
        }
    }

    /// The window is going. Work that isn't saved is left for the next start
    /// to offer: Cmd Q on a Mac, and shutting down, never ask.
    pub(super) fn last_thing(&mut self) {
        self.poll();
        if self.unsaved() {
            self.autosave(&Arc::clone(&self.doc));
            if let (Some(r), Some(h)) = (&self.recovery, self.held.take()) {
                let _ignored = r.leave(&h);
            }
        } else {
            self.let_go();
        }
    }

    /// Opens recovered work: `found`, loaded; `live` when its autosave
    /// folder is still there to go on with.
    fn reopen(
        &mut self,
        found: &Recoverable,
        loaded: Result<ll_io::project_file::Loaded, ll_io::recovery::RecoveryError>,
        live: bool,
    ) {
        match loaded {
            Ok(loaded) => {
                // Back with its file, if that's still where it was.
                let mut file = found
                    .meta
                    .path
                    .as_ref()
                    .and_then(|p| io::open_project(Path::new(p)).ok())
                    .map(|(_, f)| f);
                // Saved again since, by another window: saving asks first,
                // as for any file that isn't as this window knew it.
                if let Some(f) = &mut file
                    && io::modified_ms(&f.path) > found.meta.saved_ms
                {
                    f.bytes.clear();
                }
                self.open_piece(Opening {
                    file,
                    sources: loaded.sources,
                    newer: loaded.readability == Readability::NewerReadOnly,
                    restored: Some((live.then(|| found.id.clone()), found.meta.saved_ms)),
                    message: Some(
                        "Your work is back as it was autosaved. It isn't saved yet.".to_owned(),
                    ),
                    ..Opening::made(loaded.document)
                });
            }
            Err(e) => self.fail(format!("Couldn't bring it back: {e}")),
        }
    }

    /// Finds work to offer: what a session left whose lock is stale. A live
    /// window keeps its lock fresh every second, so its work is never
    /// offered; started again straight after a crash, the lock still looks
    /// fresh, so this looks once more when it can't be. What it finds then
    /// doesn't come between you and a piece you've already opened: a notice
    /// tells of it, and it's offered on Home.
    pub(super) fn look_for_work(&mut self, now: u64) {
        let Some(r) = &self.recovery else {
            return;
        };
        self.rescan_at = now + ll_io::recovery::STALE_MS + 2_000;
        let me = io::pid();
        let before = self.offers.len();
        for o in r.scan(now, &|p| p == me) {
            let mine = self.held.as_ref().is_some_and(|h| h.id == o.id);
            if !mine && !self.offered.contains(&o.id) {
                self.offered.push(o.id.clone());
                self.offers.push(o);
            }
        }
        self.offers
            .sort_by_key(|o| std::cmp::Reverse(o.meta.saved_ms));
        if self.offers.len() > before && self.screen != Screen::Home {
            self.offers_wait = true;
            let words = "LL Studio closed with work that wasn't saved";
            let show = Some(Do::Recover);
            self.notices.add(Tone::Warning, words.to_owned(), show);
        }
    }

    /// Offers the work the last session left unsaved; whether there's any
    /// to offer now.
    pub(super) fn recovery_dialog(&mut self) -> bool {
        let wait = self.offers_wait && self.screen != Screen::Home;
        if self.offers.is_empty() || self.work.asking.is_some() || wait {
            return false;
        }
        enum Do {
            Restore,
            Saved,
            Discard,
        }
        let mut pick = None;
        let mut later = false;
        let now = io::now_ms();
        let ctx = self.ctx.clone();
        let esc = dialog_that_stays(&ctx, "Recover your work", |ui| {
            ui.label("LL Studio closed with work that wasn't saved.");
            ui.add_space(4.0);
            for (k, o) in self.offers.iter().enumerate() {
                ui.separator();
                ui.label(format!(
                    "{} · autosaved {}",
                    o.meta.name,
                    ago(o.meta.saved_ms)
                ));
                ui.horizontal(|ui| {
                    if ui.button("Restore").clicked() {
                        pick = Some((k, Do::Restore));
                    }
                    let file = o.meta.path.as_deref().map(Path::new);
                    if file.is_some_and(io::exists)
                        && ui
                            .button("Open the saved one")
                            .on_hover_text(
                                "The project as you last saved it, without these changes",
                            )
                            .clicked()
                    {
                        pick = Some((k, Do::Saved));
                    }
                    if ui
                        .button("Discard")
                        .on_hover_text("Kept for 7 days: Find a command, Recover discarded work")
                        .clicked()
                    {
                        pick = Some((k, Do::Discard));
                    }
                });
            }
            ui.separator();
            later = ui
                .button("Not now")
                .on_hover_text("They're offered again the next time LL Studio starts")
                .clicked();
        });
        // Esc puts them off too; a click beside the question doesn't.
        if later || esc {
            self.offers.clear();
        }
        let Some(((k, what), r)) = pick.zip(self.recovery.clone()) else {
            return true;
        };
        let found = self.offers.remove(k);
        // The others wait on Home, out of the way of the one taken.
        self.offers_wait |= !matches!(what, Do::Discard);
        match what {
            Do::Restore => self.reopen(&found, r.restore(&found.id), true),
            Do::Saved | Do::Discard => {
                let _ignored = r.discard(&found.id, now);
                if let (Do::Saved, Some(p)) = (what, &found.meta.path) {
                    self.open_file(Path::new(p));
                }
            }
        }
        true
    }

    /// Lists the work turned down in the last 7 days, to bring back.
    pub(super) fn show_discarded(&mut self) {
        let found = self
            .recovery
            .as_ref()
            .map(ll_io::recovery::Recovery::discarded);
        self.ask(Asking::Discarded(found.unwrap_or_default()));
    }

    // ---- Files from the system's dialogs --------------------------------

    /// A Browse… button for `want`, where the system has file dialogs.
    pub(super) fn browse(&mut self, ui: &mut egui::Ui, want: Want) {
        if browse_button(ui) {
            self.want = Some(want);
        }
    }

    /// Opens the dialog something asked for this frame, over the window.
    pub(super) fn open_dialog(&mut self, frame: &eframe::Frame) {
        let Some(want) = self.want.take() else {
            return;
        };
        if self.dialog.is_some() {
            return; // one at a time
        }
        let (title, ask) = want.ask(&self.free_save_name());
        let start = match want {
            Want::Open | Want::SaveAs => Some(self.home_folder()),
            Want::Folder => Some(PathBuf::from(&self.export_dir)),
            _ => None, // where the last one was
        };
        if want == Want::SaveAs
            && let Some(dir) = &start
        {
            io::make_folder(dir);
        }
        let start = start.filter(|d| io::exists(d));
        self.dialog =
            dialogs::show(&ask, title, start.as_deref(), frame, &self.ctx).map(|rx| (want, rx));
    }

    /// Takes the answer of the open dialog, if it has one.
    pub(super) fn poll_dialog(&mut self) {
        use std::sync::mpsc::TryRecvError;
        let Some((want, rx)) = &self.dialog else {
            return;
        };
        let (want, paths) = match rx.try_recv() {
            Ok(paths) => (*want, paths),
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => (*want, Vec::new()),
        };
        self.dialog = None;
        self.chosen(want, &paths);
    }

    /// Uses the paths chosen for `want` (none: cancelled).
    fn chosen(&mut self, want: Want, paths: &[PathBuf]) {
        let Some(path) = paths.first() else {
            if want == Want::SaveAs {
                self.work.then = None;
            }
            return;
        };
        let text = path.display().to_string();
        match want {
            Want::Open => {
                self.open_file(path);
            }
            Want::SaveAs => {
                let named = path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case(io::PROJECT));
                if named {
                    // The system asked before replacing a file.
                    self.save_to(path.clone(), true);
                } else {
                    let path = PathBuf::from(format!("{text}.{}", io::PROJECT));
                    self.save_new(path);
                }
            }
            Want::Folder => self.set_folder(text),
            Want::Photo => self.new.photo = text,
            Want::Shape => self.new.drawing = text,
            Want::Names => self.names_path = text,
            Want::Motif => self.inlay.path = text,
            Want::Sound => self.wave.path = text,
            Want::Map => self.map.path = text,
            Want::Stars => self.stars.path = text,
            Want::Drawing => {
                for p in paths {
                    self.import.add(&p.display().to_string());
                }
            }
        }
    }

    /// Saves to `path`, asking first when something is there.
    fn save_new(&mut self, path: PathBuf) {
        if io::exists(&path) {
            self.ask(Asking::Replace(path));
        } else {
            self.save_to(path, true);
        }
    }

    /// Changes the LL Studio folder.
    pub(super) fn set_folder(&mut self, dir: String) {
        self.export_dir = dir;
        self.shell.export_dir = Some(self.export_dir.clone());
        io::save_shell(&self.shell);
    }

    // ---- The project menu, the keys and the window's title ---------------

    /// Open: the system's dialog, or a typed path.
    pub(super) fn open(&mut self) {
        if dialogs::SYSTEM {
            self.want = Some(Want::Open);
        } else {
            self.ask(Asking::Open(String::new()));
        }
    }

    /// Asks for a new name.
    pub(super) fn ask_name(&mut self) {
        if !self.newer_only("rename") {
            let name = self.title();
            self.ask(Asking::Rename {
                of: None,
                name,
                why: String::new(),
            });
        }
    }

    /// Shows the piece's file in Finder or Explorer (or, before it has one,
    /// the LL Studio folder).
    pub(super) fn show_in_folder(&mut self) {
        let path = match &self.work.file {
            Some(f) => f.path.clone(),
            None => {
                let dir = PathBuf::from(&self.export_dir);
                io::make_folder(&dir);
                dir
            }
        };
        if let Err(e) = io::reveal(&path) {
            self.fail(e);
        }
    }

    /// Asks something in the middle of the window.
    pub(super) fn ask(&mut self, what: Asking) {
        self.work.asking = Some(what);
        self.work.fresh = true;
    }

    /// The project menu.
    pub(super) fn project_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Project", |ui| {
            let item = |ui: &mut egui::Ui, name: &str, keys: Option<KeyboardShortcut>, on: bool| {
                let mut b = egui::Button::new(name);
                if let Some(k) = keys {
                    b = b.shortcut_text(keys_of(ui.ctx(), &k));
                }
                ui.add_enabled(on, b).clicked()
            };
            if item(ui, "New piece…", Some(keys::NEW), true) {
                self.open_window(Window::NewPiece);
            }
            if item(ui, "Open…", Some(keys::OPEN), true) {
                self.open();
            }
            let recent = self.shell.recent.clone();
            ui.add_enabled_ui(!recent.is_empty(), |ui| {
                ui.menu_button("Open recent", |ui| {
                    for r in recent.iter().map(Path::new).filter(|p| io::exists(p)) {
                        let b = ui.button(io::stem(r));
                        if b.on_hover_text(r.display().to_string()).clicked() {
                            self.open_file(r);
                        }
                    }
                });
            });
            ui.separator();
            let can = !self.work.newer;
            if item(ui, "Save", Some(keys::SAVE), can) {
                self.save();
            }
            if item(ui, "Save as…", Some(keys::SAVE_AS), can) {
                self.save_as();
            }
            if item(ui, "Rename…", None, can) {
                self.ask_name();
            }
            if item(ui, "Show in folder", None, true) {
                self.show_in_folder();
            }
            ui.separator();
            if item(ui, "Recover discarded work…", None, self.recovery.is_some()) {
                self.show_discarded();
            }
            ui.separator();
            if item(ui, "Close", Some(keys::CLOSE), true) {
                self.leave_for(Leave::Home);
            }
        });
    }

    /// The keys that work anywhere in the window, unless it's asking
    /// something.
    pub(super) fn shortcuts(&mut self) {
        if self.work.asking.is_some() || self.dialog.is_some() {
            return;
        }
        let ctx = self.ctx.clone();
        self.press_ends_typing();
        let hit = |k: KeyboardShortcut| ctx.input_mut(|i| i.consume_shortcut(&k));
        if hit(keys::PALETTE) {
            if self.palette_open {
                self.palette_open = false;
            } else {
                self.open_palette();
            }
        }
        if self.palette_open || self.first_run_step != 0 {
            return;
        }
        if self.hit_once_typed(keys::NEW) {
            self.open_window(Window::NewPiece);
        }
        if self.hit_once_typed(keys::OPEN) {
            self.open();
        }
        if hit(keys::PREFS) {
            self.open_window(Window::Preferences);
        }
        // The longer of two that start the same goes first, here and below.
        if hit(keys::LARGER[0]) || hit(keys::LARGER[1]) {
            self.resize_interface(1);
        }
        if hit(keys::SMALLER) {
            self.resize_interface(-1);
        }
        if hit(keys::FULL_SIZE) {
            self.resize_interface(0);
        }
        if self.screen == Screen::Home {
            return;
        }
        if hit(keys::ZOOM_IN[0]) || hit(keys::ZOOM_IN[1]) {
            self.zoom_by(1.25);
        }
        if hit(keys::ZOOM_OUT) {
            self.zoom_by(0.8);
        }
        if hit(keys::FIT) {
            self.zoom_fit();
        }
        // A window over the screen goes first.
        if self.hit_once_typed(keys::CLOSE) {
            if self.windows.top().is_some() {
                self.close_window();
            } else {
                self.leave_for(Leave::Home);
            }
        }
        if self.screen != Screen::Editor {
            return;
        }
        if self.hit_once_typed(keys::SAVE_AS) {
            self.save_as();
        }
        if self.hit_once_typed(keys::SAVE) {
            self.save();
        }
        if self.hit_once_typed(keys::EXPORT) {
            self.show_workspace(Workspace::Export);
        }
        // While you're typing, undo is the text's.
        if !ctx.text_edit_focused() {
            if hit(keys::REDO) || hit(keys::REDO_Y) {
                self.redo();
            }
            if hit(keys::UNDO) {
                self.undo();
            }
        }
    }

    /// What's typed in a box goes in as the mouse goes down beside it, so
    /// it's there for the button that's clicked.
    fn press_ends_typing(&self) {
        let ctx = &self.ctx;
        let press = ctx.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()));
        let Some(at) = press.flatten().filter(|_| ctx.text_edit_focused()) else {
            return;
        };
        let typed = ctx
            .memory(egui::Memory::focused)
            .and_then(|id| ctx.read_response(id));
        if typed.is_some_and(|r| !r.rect.contains(at)) {
            ctx.memory_mut(egui::Memory::stop_text_input);
        }
    }

    /// Whether `k` was pressed. Pressed while something's typed, it counts
    /// in the next frame, when that has gone in: Save saves it too.
    fn hit_once_typed(&mut self, k: KeyboardShortcut) -> bool {
        if self.after_typing == Some(k) {
            self.after_typing = None;
            return true;
        }
        if !self.ctx.input_mut(|i| i.consume_shortcut(&k)) {
            return false;
        }
        if !self.ctx.text_edit_focused() {
            return true;
        }
        self.ctx.memory_mut(egui::Memory::stop_text_input);
        self.after_typing = Some(k);
        self.ctx.request_repaint();
        false
    }

    /// Keeps the window's title in step: "● Name — LL Studio", the dot when
    /// there are changes to save.
    pub(super) fn show_title(&mut self) {
        let title = match self.screen {
            Screen::Home => "LL Studio".to_owned(),
            Screen::Tool(t) => format!("{} — LL Studio", t.name()),
            Screen::Editor => {
                let dot = if self.unsaved() { "● " } else { "" };
                format!("{dot}{} — LL Studio", self.title())
            }
        };
        if title != self.window_title {
            self.ctx
                .send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
    }

    /// Holds the window open while there's something to save.
    pub(super) fn mind_the_close(&mut self) {
        let closing = self.ctx.input(|i| i.viewport().close_requested());
        if !closing || self.quitting || !self.unsaved() {
            return;
        }
        self.ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        // It may be closed from the Dock or the taskbar, out of sight.
        self.ctx
            .send_viewport_cmd(ViewportCommand::Minimized(false));
        self.ctx.send_viewport_cmd(ViewportCommand::Focus);
        self.leave_for(Leave::Quit);
    }

    // ---- The questions ---------------------------------------------------

    /// Shows the question the window is waiting on, and acts on the answer.
    pub(super) fn questions(&mut self) {
        let Some(asking) = self.work.asking.take() else {
            return;
        };
        let fresh = std::mem::take(&mut self.work.fresh);
        let ctx = self.ctx.clone();
        match asking {
            Asking::Leave(to) => self.ask_leave(&ctx, to, fresh),
            Asking::SaveAs { name, folder } => self.ask_save_as(&ctx, name, folder, fresh),
            Asking::Replace(path) => {
                let text = format!(
                    "There's already a project called {} there.",
                    io::stem(&path)
                );
                match choice(
                    &ctx,
                    "Replace it?",
                    &[&text, "Replacing it can't be undone."],
                    &["Keep both", "Replace", "Cancel"],
                    fresh,
                ) {
                    None => self.work.asking = Some(Asking::Replace(path)),
                    // Back to the name, with a number that's free.
                    Some(0) => {
                        let dir = path.parent().unwrap_or(Path::new("")).to_path_buf();
                        let free = ll_io::names::free_name(&io::stem(&path), &|n| {
                            io::exists(&io::project_path(&dir, n))
                        });
                        self.save_to(io::project_path(&dir, &free), true);
                    }
                    Some(1) => self.save_to(path, true),
                    Some(_) => self.work.then = None,
                }
            }
            Asking::Changed(path) => {
                let text = format!(
                    "{} was changed by another window or program since you opened it. Saving here replaces that.",
                    io::stem(&path)
                );
                match choice(
                    &ctx,
                    "The file has changed",
                    &[&text],
                    &["Save as…", "Replace it", "Cancel"],
                    fresh,
                ) {
                    None => self.work.asking = Some(Asking::Changed(path)),
                    Some(0) => self.save_as(),
                    Some(1) => self.save_to(path, true),
                    Some(_) => self.work.then = None,
                }
            }
            Asking::NotSaved(why) => {
                match choice(
                    &ctx,
                    "Not saved",
                    &[&why, "Your work is still here."],
                    &["Save as…", "OK"],
                    fresh,
                ) {
                    None => self.work.asking = Some(Asking::NotSaved(why)),
                    Some(0) => self.save_as(),
                    Some(_) => self.work.then = None,
                }
            }
            Asking::Open(path) => self.ask_open(&ctx, path, fresh),
            Asking::Rename { of, name, why } => self.ask_rename(&ctx, of, (name, why), fresh),
            Asking::Discarded(found) => self.ask_discarded(&ctx, found),
        }
    }

    fn ask_leave(&mut self, ctx: &egui::Context, to: Leave, fresh: bool) {
        let title = format!("Save changes to {}?", self.title());
        let kept = "If you don't, a copy is kept for 7 days (Project, Recover discarded work).";
        let lines: &[&str] = if self.recovery.is_some() {
            &[kept]
        } else {
            &[]
        };
        match choice(ctx, &title, lines, &["Save", "Don't save", "Cancel"], fresh) {
            None => self.work.asking = Some(Asking::Leave(to)),
            Some(0) => {
                self.work.then = Some(to);
                self.save();
            }
            Some(1) => {
                self.let_go();
                // Nothing is left to ask about.
                self.work.saved = Some((Arc::clone(&self.doc.project), self.doc.acks.clone()));
                self.go(to);
            }
            Some(_) => {}
        }
    }

    fn ask_save_as(
        &mut self,
        ctx: &egui::Context,
        mut name: String,
        mut folder: String,
        fresh: bool,
    ) {
        let mut done = None;
        let modal = dialog(ctx, "Save as", |ui| {
            ui.set_width(ui.max_rect().width());
            ui.row("Name", |ui, id| {
                let r = ui.field(TextEdit::singleline(&mut name)).labelled_by(id);
                if fresh {
                    select_all(ui, &r, &name);
                }
            });
            ui.row("Folder", |ui, id| {
                ui.field(TextEdit::singleline(&mut folder)).labelled_by(id);
            });
            let path = io::project_path(Path::new(folder.trim()), &name);
            let ok = !name.trim().is_empty() && !folder.trim().is_empty();
            ui.weak(path.display().to_string());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let save =
                    ui.add_enabled(ok, Primary("Save")).clicked() || (ok && entered(ui, fresh));
                if save {
                    done = Some(Some(path));
                }
                if ui.button("Cancel").clicked() {
                    done = Some(None);
                }
            });
        });
        match done {
            Some(Some(path)) => {
                let own = self.work.file.as_ref().is_some_and(|f| f.path == path);
                if own {
                    self.save_to(path, false);
                } else {
                    self.save_new(path);
                }
            }
            Some(None) => self.work.then = None,
            None if modal => self.work.then = None,
            None => self.work.asking = Some(Asking::SaveAs { name, folder }),
        }
    }

    fn ask_open(&mut self, ctx: &egui::Context, mut path: String, fresh: bool) {
        let mut done = None;
        self.look_for_projects(ctx);
        let modal = dialog(ctx, "Open a project", |ui| {
            ui.set_width(ui.max_rect().width());
            for f in self.projects.newest(12) {
                let b = ui.button(format!("{} · {}", f.name, ago(f.at)));
                if b.on_hover_text(f.path.display().to_string()).clicked() {
                    done = Some(Some(f.path.clone()));
                }
            }
            ui.add_space(6.0);
            ui.row("Or its path", |ui, id| {
                let e = TextEdit::singleline(&mut path).hint_text("a .llproj file");
                let r = ui.field(e).labelled_by(id);
                if fresh {
                    r.request_focus();
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let ok = !path.trim().is_empty();
                if ui.add_enabled(ok, Primary("Open")).clicked() || (ok && entered(ui, fresh)) {
                    done = Some(Some(PathBuf::from(path.trim())));
                }
                if ui.button("Cancel").clicked() {
                    done = Some(None);
                }
            });
        });
        match done {
            Some(Some(p)) => {
                if !self.open_file(&p) {
                    self.work.asking = Some(Asking::Open(path));
                }
            }
            Some(None) => {}
            None if modal => {}
            None => self.work.asking = Some(Asking::Open(path)),
        }
    }

    fn ask_rename(
        &mut self,
        ctx: &egui::Context,
        of: Option<PathBuf>,
        (mut name, why): (String, String),
        fresh: bool,
    ) {
        let mut done = None;
        let modal = dialog(ctx, "Rename", |ui| {
            ui.set_width(ui.max_rect().width());
            ui.row("Name", |ui, id| {
                let r = ui.field(TextEdit::singleline(&mut name)).labelled_by(id);
                if fresh {
                    select_all(ui, &r, &name);
                }
            });
            if !why.is_empty() {
                ui.notice(Tone::Error, why.as_str());
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add(Primary("Rename")).clicked() || entered(ui, fresh) {
                    done = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    done = Some(false);
                }
            });
        });
        match done {
            Some(true) => {
                let named = match &of {
                    Some(path) => self.rename_file(path, &name),
                    None => self.rename(&name),
                };
                if let Err(why) = named {
                    self.ask(Asking::Rename { of, name, why });
                }
            }
            Some(false) => {}
            None if modal => {}
            None => self.work.asking = Some(Asking::Rename { of, name, why }),
        }
    }

    fn ask_discarded(&mut self, ctx: &egui::Context, found: Vec<Recoverable>) {
        let mut done = None;
        let modal = dialog(ctx, "Recover discarded work", |ui| {
            if found.is_empty() {
                ui.label("Nothing was discarded in the last 7 days.");
            }
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    for (k, f) in found.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(format!("{} · {}", f.meta.name, ago(f.meta.saved_ms)));
                            if ui.button("Bring back").clicked() {
                                done = Some(Some(k));
                            }
                        });
                    }
                });
            ui.add_space(6.0);
            if ui.button("Close").clicked() {
                done = Some(None);
            }
        });
        match (done, self.recovery.clone()) {
            (Some(Some(k)), Some(r)) => {
                self.reopen(&found[k], r.restore_discarded(&found[k].id), false);
            }
            (None, _) if !modal => self.work.asking = Some(Asking::Discarded(found)),
            _ => {}
        }
    }
}

/// A Browse… button, where the system has file dialogs; true when it's
/// pressed.
pub(super) fn browse_button(ui: &mut egui::Ui) -> bool {
    dialogs::SYSTEM && ui.button("Browse…").clicked()
}

/// The width left for a path's field that has `full` without its Browse…
/// button.
pub(super) const fn path_width(full: f32) -> f32 {
    if dialogs::SYSTEM { full - 74.0 } else { full }
}

/// Enter was pressed in a dialog (not the press that opened it).
fn entered(ui: &egui::Ui, fresh: bool) -> bool {
    !fresh && ui.input(|i| i.key_pressed(Key::Enter))
}

/// Puts the cursor in a text field with everything in it selected.
fn select_all(ui: &egui::Ui, r: &egui::Response, text: &str) {
    use egui::text::{CCursor, CCursorRange};
    r.request_focus();
    let mut state = egui::TextEdit::load_state(ui.ctx(), r.id).unwrap_or_default();
    let all = CCursorRange::two(CCursor::new(0), CCursor::new(text.chars().count()));
    state.cursor.set_char_range(Some(all));
    state.store(ui.ctx(), r.id);
}

/// The Save button's tooltip.
pub(super) fn save_words(ctx: &egui::Context) -> String {
    format!("Save the project ({})", keys_of(ctx, &keys::SAVE))
}

/// The zoom's tooltips: closer, further and fit.
pub(super) fn zoom_words(ctx: &egui::Context) -> (String, String, String) {
    (
        format!("Zoom in ({})", keys_of(ctx, &keys::ZOOM_IN[0])),
        format!("Zoom out ({})", keys_of(ctx, &keys::ZOOM_OUT)),
        format!(
            "Fit the whole piece ({}, or double-click)",
            keys_of(ctx, &keys::FIT)
        ),
    )
}

/// Undo's and redo's keys as this system writes them, for the tooltips.
pub(super) fn undo_words(ctx: &egui::Context) -> (String, String) {
    (
        format!("Undo ({})", keys_of(ctx, &keys::UNDO)),
        format!("Redo ({})", keys_of(ctx, &keys::REDO)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::new_document;
    use crate::app::testing::{
        Window, at, bytes, click, new_piece, press_save, projects, save_as, small, type_name,
        until, window, window_with,
    };
    use crate::app::window::Window as Over;
    use egui_kittest::kittest::Queryable;
    use ll_engine::key::Lod;
    use ll_gen::recipe::Wood;
    use ll_model::again::Keep;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    /// A window that keeps its recovery in `root`, as one started now would.
    fn window_recovering(root: &Path) -> Window {
        let r = ll_io::recovery::Recovery::new(root);
        window_with(move |app| {
            app.recovery = Some(r);
            app.look_for_work(io::now_ms());
        })
    }

    /// Changes the piece, and waits until the engine has too: its document
    /// has then taken the place of the window's own, which is its equal.
    fn change(h: &mut Window) {
        // A new draw each time: the same one again would change nothing.
        static SALT: AtomicU64 = AtomicU64::new(1);
        let salt = SALT.fetch_add(1, Ordering::Relaxed);
        h.state_mut().send_edit(Edit::Shuffle { salt });
        let own = Arc::clone(h.state().newest());
        until(h, "the engine's answer", |a| {
            !Arc::ptr_eq(&a.doc.project, &own)
        });
    }

    /// Asks the window to close; what it answers.
    fn close(h: &mut Window) -> Vec<ViewportCommand> {
        h.input_mut()
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .events
            .push(egui::ViewportEvent::Close);
        h.step();
        h.output().viewport_output[&egui::ViewportId::ROOT]
            .commands
            .clone()
    }

    // The bug this module is for: two pieces of a style, one file.
    #[test]
    fn saving_a_second_piece_never_replaces_the_first() {
        let mut h = window();
        new_piece(&mut h, "Lace mandala");
        save_as(&mut h, "Lace mandala");
        let first = bytes(&at(&h, "Lace mandala"));
        // The next one has a name of its own from the start.
        new_piece(&mut h, "Lace mandala");
        assert_eq!(h.state().title(), "Lace mandala 2");
        change(&mut h);
        // Typing the first one's name asks, and Keep both keeps both.
        h.state_mut().save();
        h.run_steps(2);
        type_name(&mut h, "Lace mandala");
        press_save(&mut h);
        assert!(h.query_by_label("Replace it?").is_some());
        click(&mut h, "Keep both");
        until(&mut h, "saved", |a| !a.unsaved());
        assert_eq!(projects(&h), ["Lace mandala", "Lace mandala 2"]);
        assert_eq!(bytes(&at(&h, "Lace mandala")), first);
        assert_eq!(h.state().title(), "Lace mandala 2");
        // Replace replaces, and only then.
        h.state_mut().save_as();
        h.run_steps(2);
        type_name(&mut h, "Lace mandala");
        press_save(&mut h);
        click(&mut h, "Cancel");
        assert_eq!(bytes(&at(&h, "Lace mandala")), first);
        h.state_mut().save_as();
        h.run_steps(2);
        type_name(&mut h, "Lace mandala");
        press_save(&mut h);
        click(&mut h, "Replace");
        until(&mut h, "replaced", |a| a.title() == "Lace mandala");
        assert_ne!(bytes(&at(&h, "Lace mandala")), first);
    }

    #[test]
    fn a_new_piece_is_called_after_its_style() {
        let mut h = window();
        new_piece(&mut h, Style::Lace.name());
        let restyle = |h: &mut Window, style: Style| {
            let recipe = h.state().doc.project.recipe.as_deref().cloned();
            let mut recipe = recipe.unwrap();
            style.id().clone_into(&mut recipe.style);
            h.state_mut().rebuild(&recipe, Keep::YOURS);
            until(h, "made again", |a| {
                let now = a.doc.project.recipe.as_ref();
                now.is_some_and(|r| r.style == style.id())
            });
        };
        restyle(&mut h, Style::Vortex);
        assert_eq!(h.state().title(), "Vortex");
        // Undo brings the name back with the piece.
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        until(&mut h, "undone", |a| a.title() == "Lace mandala");
        // Changing anything else changes no name.
        let recipe = h.state().doc.project.recipe.as_deref().cloned();
        let mut recipe = recipe.unwrap();
        recipe.layers = 4;
        h.state_mut().rebuild(&recipe, Keep::YOURS);
        until(&mut h, "four layers", |a| {
            a.doc.project.piece.layers.len() == 4
        });
        assert_eq!(h.state().title(), "Lace mandala");
        // A name that was typed stays, whatever the piece becomes.
        h.state_mut().send_edit(Edit::Rename("For Leo".to_owned()));
        until(&mut h, "renamed", |a| a.title() == "For Leo");
        restyle(&mut h, Style::Vortex);
        assert_eq!(h.state().title(), "For Leo");
        // So does a file's, even one that a style has too.
        save_as(&mut h, "Maze");
        restyle(&mut h, Style::Lace);
        assert_eq!(h.state().title(), "Maze");
        h.state_mut().save();
        until(&mut h, "saved", |a| !a.unsaved());
        // The next one of a style there's a file of is numbered.
        new_piece(&mut h, Style::Lace.name());
        restyle(&mut h, Style::Maze);
        assert_eq!(h.state().title(), "Maze 2");
        restyle(&mut h, Style::Kolam);
        assert_eq!(h.state().title(), "Kolam");
    }

    /// Export pressed before the checks are done goes on when they are,
    /// unless the piece has changed by then.
    #[test]
    fn an_export_waits_for_the_checks() {
        let mut h = window();
        new_piece(&mut h, "Mine");
        let folder = PathBuf::from(&h.state().export_dir).join("Mine");
        h.state_mut().export_sheets();
        until(&mut h, "exported", |a| !a.last_export.is_empty());
        assert!(io::exists(&folder.join("00_mandala_assembly.html")));
        assert!(!h.state().work.export_waits);
        // A change that comes with it is waited for too.
        h.state_mut().last_export.clear();
        h.state_mut().send_edit(Edit::Shuffle { salt: 77 });
        h.state_mut().export_sheets();
        until(&mut h, "exported again", |a| !a.last_export.is_empty());
        let (rev, lod, _) = h.state().eval.as_ref().unwrap();
        assert_eq!((*rev, *lod), (h.state().rev, Lod::Full));
        // So is another wood, whose walls have to be thicker than these.
        assert!(h.query_by_label("Checked").is_some());
        h.state_mut().last_export.clear();
        h.state_mut().material = "walnut-3mm-20w".to_owned();
        h.state_mut().send_profiles();
        h.state_mut().export_sheets();
        h.step();
        assert!(h.query_by_label("Checked").is_none());
        until(&mut h, "the checks for walnut", |a| {
            let said = a.notices.last();
            said.starts_with("Not exported: ") && said.contains(" notes to check")
        });
        assert!(h.query_by_label("Checked").is_some());
        assert!(h.state().last_export.is_empty());
        h.state_mut().material = crate::app::DEFAULT_MATERIAL.to_owned();
        h.state_mut().send_profiles();
        // One that comes after it calls it off, and says so.
        h.state_mut().send_edit(Edit::Shuffle { salt: 78 });
        h.state_mut().export_sheets();
        until(&mut h, "waiting", |a| {
            a.work.export_waits || !a.last_export.is_empty()
        });
        if h.state().work.export_waits {
            h.state_mut().send_edit(Edit::Shuffle { salt: 79 });
            assert!(!h.state().work.export_waits);
            assert_eq!(
                h.state().notices.last(),
                "Not exported: the piece changed first."
            );
        }
    }

    /// An export is of the piece as it was when it was asked for, whatever
    /// has been done to it since.
    #[test]
    fn an_export_is_of_the_piece_as_it_was() {
        let mut h = window();
        new_piece(&mut h, "Mine");
        until(&mut h, "checked", |a| {
            a.eval.as_ref().is_some_and(|e| e.1 == Lod::Full)
        });
        h.state().engine.hold();
        h.state_mut().export_sheets();
        let recipe = h.state().recipe().unwrap();
        assert_eq!(recipe.layers, 3);
        let fewer = Recipe {
            layers: 2,
            ..(*recipe).clone()
        };
        h.state_mut().change_piece(&fewer, true);
        h.run_steps(2);
        let layers = |h: &Window| h.state().doc.project.piece.layers.len();
        assert_eq!(layers(&h), 2, "while the engine is busy");
        h.state().engine.go_on();
        until(&mut h, "exported", |a| !a.last_export.is_empty());
        let names: Vec<&str> = h.state().last_export.iter().map(|f| f.0.as_str()).collect();
        let names = names.join(" ");
        assert!(names.contains("L3of3-FRONT"), "{names}");
        assert_eq!(layers(&h), 2);
    }

    #[test]
    fn a_project_from_another_folder_is_saved_back_there() {
        let mut h = window();
        let there = io::project_path(Path::new(&io::default_export_dir()), "Lotus");
        io::save_project(&there, None, &small(), &Sources::new()).unwrap();
        let before = bytes(&there);
        h.state_mut().open_file(&there);
        h.run_steps(2);
        assert_eq!(h.state().title(), "Lotus");
        assert!(!h.state().unsaved(), "just as its file has it");
        change(&mut h);
        assert!(h.query_by_label("unsaved").is_some());
        click(&mut h, "Save");
        until(&mut h, "saved", |a| !a.unsaved());
        assert_ne!(bytes(&there), before);
        assert!(projects(&h).is_empty(), "nothing in the LL Studio folder");
        assert_eq!(h.state().shell.recent, [there.display().to_string()]);
    }

    #[test]
    fn every_way_out_asks_first() {
        let mut h = window();
        let other = at(&h, "Other");
        io::save_project(&other, None, &small(), &Sources::new()).unwrap();
        new_piece(&mut h, "Mine");
        type Way = fn(&mut App, &Path);
        let ways: [(&str, Way); 6] = [
            ("home", |a, _| a.leave_for(Leave::Home)),
            ("a sample", |a, _| a.open_piece(Opening::sample(small()))),
            ("another piece", |a, _| a.open_piece(Opening::made(small()))),
            ("a file", |a, p| {
                a.open_file(p);
            }),
            ("closing", |a, _| a.leave_for(Leave::Quit)),
            ("a file from the system's dialog", |a, p| {
                a.chosen(Want::Open, &[p.to_path_buf()]);
            }),
        ];
        for (what, go) in ways {
            go(h.state_mut(), &other);
            h.run_steps(3);
            assert!(
                h.query_by_label("Save changes to Mine?").is_some(),
                "{what} asks"
            );
            assert_eq!(h.state().title(), "Mine", "{what} hasn't gone yet");
            click(&mut h, "Cancel");
            assert_eq!(h.state().title(), "Mine", "{what} stays");
            assert!(h.state().unsaved() && !h.state().quitting, "{what}");
        }
        // Don't save goes where it was going.
        h.state_mut().open_file(&other);
        h.run_steps(3);
        click(&mut h, "Don't save");
        assert_eq!(h.state().title(), "Other");
        // With nothing to save there's nothing to ask.
        h.state_mut().leave_for(Leave::Home);
        assert!(h.state().screen == Screen::Home);
    }

    #[test]
    fn save_goes_on_only_once_it_is_saved() {
        let mut h = window();
        new_piece(&mut h, "Mine");
        // A folder that can't be made: its parent is a file.
        let file = at(&h, "In the way");
        io::save_project(&file, None, &small(), &Sources::new()).unwrap();
        h.state_mut().leave_for(Leave::Home);
        h.run_steps(3);
        // Enter is Save.
        h.key_press(Key::Enter);
        h.run_steps(3);
        assert!(h.query_by_label("Save as").is_some(), "it has no file yet");
        h.state_mut().work.asking = Some(Asking::SaveAs {
            name: "Mine".to_owned(),
            folder: file.join("sub").display().to_string(),
        });
        h.run_steps(2);
        press_save(&mut h);
        until(&mut h, "it says so", |a| {
            matches!(a.work.asking, Some(Asking::NotSaved(_)))
        });
        assert!(h.query_by_label("Not saved").is_some());
        assert!(h.state().unsaved(), "and stays with the piece");
        // Save as again, somewhere that works, and it goes Home.
        click(&mut h, "Save as…");
        press_save(&mut h);
        until(&mut h, "home", |a| a.screen == Screen::Home);
        assert_eq!(projects(&h), ["In the way", "Mine"]);
    }

    #[test]
    fn undoing_back_to_what_was_saved_leaves_nothing_to_save() {
        let mut h = window();
        new_piece(&mut h, "Mine");
        save_as(&mut h, "Mine");
        assert_eq!(h.state().window_title, "Mine — LL Studio");
        change(&mut h);
        assert!(h.state().unsaved());
        assert_eq!(h.state().window_title, "● Mine — LL Studio");
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        until(&mut h, "undone", |a| !a.unsaved());
        h.key_press_modifiers(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);
        until(&mut h, "redone", App::unsaved);
    }

    /// A number counts once it's typed, all of it as one change; Save, by
    /// its keys or its button, waits for it.
    #[test]
    fn a_typed_number_is_one_change_and_is_saved() {
        let mut h = window();
        new_piece(&mut h, "Mine");
        save_as(&mut h, "Mine");
        let size = |a: &App| a.doc.project.piece.outline.size().0 / 1_000;
        let type_size = |h: &mut Window, digits: &str| {
            h.get_by_role_and_label(egui::Role::SpinButton, "Size")
                .click();
            h.run_steps(3);
            for d in digits.chars() {
                h.event(egui::Event::Text(d.to_string()));
                h.run_steps(2);
            }
        };
        let saved = |h: &Window| {
            let doc = ll_io::project_file::from_bytes(&bytes(&at(h, "Mine")));
            let doc = doc.unwrap().document;
            doc.project.piece.outline.size().0 / 1_000
        };
        type_size(&mut h, "200");
        assert!(size(h.state()) == 160 && !h.state().unsaved());
        h.key_press_modifiers(Modifiers::COMMAND, Key::S);
        until(&mut h, "saved", |a| size(a) == 200 && !a.unsaved());
        assert_eq!(saved(&h), 200);
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        until(&mut h, "undone in one step", |a| size(a) == 160);
        type_size(&mut h, "180");
        h.get_by_label("Save").click();
        until(&mut h, "saved", |a| size(a) == 180 && !a.unsaved());
        assert_eq!(saved(&h), 180);
        // Esc leaves it as it was.
        type_size(&mut h, "220");
        h.key_press(Key::Escape);
        h.run_steps(5);
        // Whatever it sent would have been answered before this is.
        h.get_by_label("Backlit").click();
        until(&mut h, "backlit", |a| a.doc.project.piece.make.backlit);
        assert_eq!(size(h.state()), 180);
    }

    #[test]
    fn undo_is_the_texts_while_typing() {
        let mut h = window();
        new_piece(&mut h, "Mine");
        change(&mut h);
        let changed = Arc::clone(&h.state().doc.project);
        click(&mut h, "Export");
        h.state_mut().palette_open = false;
        h.state_mut().open_window(Over::Preferences);
        h.run_steps(3);
        h.get_by_label("LL Studio folder").focus();
        h.run_steps(2);
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        for _ in 0..20 {
            h.step();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(Arc::ptr_eq(&h.state().doc.project, &changed));
    }

    #[test]
    fn a_reopened_project_keeps_its_live_controls() {
        let mut h = window();
        new_piece(&mut h, "Mine");
        save_as(&mut h, "Mine");
        h.state_mut().leave_for(Leave::Home);
        h.run_steps(2);
        click(&mut h, "Mine · just now");
        let recipe = h.state().doc.project.recipe.as_deref().cloned();
        let mut recipe = recipe.expect("it's saved with what it was made from");
        recipe.layers = 4;
        h.state_mut().rebuild(&recipe, Keep::YOURS);
        until(&mut h, "made again", |a| {
            a.doc.project.piece.layers.len() == 4
        });
    }

    #[test]
    fn closing_asks_and_then_closes() {
        let mut h = window();
        new_piece(&mut h, "Mine");
        let said = close(&mut h);
        assert!(said.contains(&ViewportCommand::CancelClose), "{said:?}");
        h.run_steps(2);
        assert!(h.query_by_label("Save changes to Mine?").is_some());
        click(&mut h, "Don't save");
        assert!(h.state().quitting);
        let said = close(&mut h);
        assert!(!said.contains(&ViewportCommand::CancelClose), "{said:?}");
        // With nothing to save it closes at once.
        let mut h = window();
        let said = close(&mut h);
        assert!(!said.contains(&ViewportCommand::CancelClose), "{said:?}");
    }

    // Cmd Q on a Mac, and shutting down, never ask.
    #[test]
    fn quitting_leaves_unsaved_work_for_the_next_start() {
        let root = PathBuf::from(io::default_export_dir());
        let mut h = window_recovering(&root);
        new_piece(&mut h, "Mine");
        change(&mut h);
        let there = io::project_path(Path::new(&io::default_export_dir()), "Lotus");
        h.state_mut().last_thing();
        drop(h);
        // Started again at once: it's offered, and comes back as it was.
        let mut h = window_recovering(&root);
        assert!(h.query_by_label_contains("Mine · autosaved").is_some());
        click(&mut h, "Restore");
        assert_eq!(h.state().title(), "Mine");
        assert!(h.state().unsaved() && h.state().work.restored.is_some());
        assert!(h.query_by_label("restored").is_some());
        // Saved, it's not offered again.
        let to = there.clone();
        h.state_mut().save_to(to, true);
        until(&mut h, "saved", |a| !a.unsaved());
        assert!(h.state().work.restored.is_none());
        h.state_mut().last_thing();
        drop(h);
        assert!(window_recovering(&root).state().offers.is_empty());
        // A project with a file goes back to it.
        let mut h = window_recovering(&root);
        h.state_mut().open_file(&there);
        change(&mut h);
        h.state_mut().last_thing();
        drop(h);
        let mut h = window_recovering(&root);
        click(&mut h, "Restore");
        assert_eq!(h.state().title(), "Lotus");
        let file = h.state().work.file.as_ref().map(|f| f.path.clone());
        assert!(file.as_ref() == Some(&there) && h.state().unsaved());
        h.state_mut().save();
        until(&mut h, "saved back", |a| !a.unsaved());
    }

    /// A stray click doesn't lose sight of unsaved work; Esc puts it off to
    /// the next start.
    #[test]
    fn the_offer_goes_away_with_esc_not_with_a_click_beside_it() {
        let root = PathBuf::from(io::default_export_dir());
        let mut h = window_recovering(&root);
        new_piece(&mut h, "Mine");
        change(&mut h);
        h.state_mut().last_thing();
        drop(h);
        let mut h = window_recovering(&root);
        let offered = |h: &Window| h.query_by_label("Recover your work").is_some();
        h.hover_at(egui::pos2(20.0, 400.0));
        h.drag_at(egui::pos2(20.0, 400.0));
        h.drop_at(egui::pos2(20.0, 400.0));
        h.run_steps(3);
        assert!(offered(&h));
        h.key_press(Key::Escape);
        h.run_steps(3);
        assert!(!offered(&h) && h.state().screen == Screen::Home);
        h.state_mut().last_thing();
        drop(h);
        assert!(offered(&window_recovering(&root)));
    }

    #[test]
    fn work_found_late_doesnt_come_between_you_and_your_piece() {
        let root = PathBuf::from(io::default_export_dir());
        let mut h = window_recovering(&root);
        new_piece(&mut h, "Mine");
        change(&mut h);
        h.state_mut().last_thing();
        drop(h);
        // Started again at once, and at work before the lock is stale.
        let r = ll_io::recovery::Recovery::new(&root);
        let mut h = window_with(move |app| app.recovery = Some(r));
        new_piece(&mut h, "Another");
        h.state_mut().look_for_work(io::now_ms());
        h.run_steps(3);
        let offered = |h: &Window| h.query_by_label("Recover your work").is_some();
        assert!(!offered(&h) && h.state().notices.last().contains("wasn't saved"));
        click(&mut h, "Show");
        assert!(offered(&h));
    }

    #[test]
    fn work_turned_down_can_be_brought_back() {
        let root = PathBuf::from(io::default_export_dir());
        let mut h = window_recovering(&root);
        new_piece(&mut h, "Mine");
        change(&mut h);
        let mine = Arc::clone(&h.state().doc.project);
        h.state_mut().leave_for(Leave::Home);
        h.run_steps(3);
        click(&mut h, "Don't save");
        assert!(h.state().screen == Screen::Home);
        h.state_mut().show_discarded();
        h.run_steps(2);
        assert!(h.query_by_label("Mine · just now").is_some());
        click(&mut h, "Bring back");
        assert_eq!(h.state().title(), "Mine");
        assert_eq!(h.state().doc.project.piece, mine.piece);
        assert!(h.state().unsaved());
    }

    #[test]
    fn a_file_changed_elsewhere_is_asked_about() {
        let mut h = window();
        new_piece(&mut h, "Mine");
        save_as(&mut h, "Mine");
        let path = at(&h, "Mine");
        // Another window saves it.
        let theirs = io::save_project(
            &path,
            None,
            &new_document(2, 100, Style::Rosette, false, Wood::PLY),
            &Sources::new(),
        )
        .unwrap();
        change(&mut h);
        h.state_mut().save();
        until(&mut h, "it asks", |a| {
            matches!(a.work.asking, Some(Asking::Changed(_)))
        });
        assert!(h.query_by_label("The file has changed").is_some());
        assert_eq!(bytes(&path), theirs, "not replaced");
        click(&mut h, "Replace it");
        until(&mut h, "saved", |a| !a.unsaved());
        assert_ne!(bytes(&path), theirs);
    }

    #[test]
    fn renaming_renames_the_file_and_never_over_another() {
        let mut h = window();
        new_piece(&mut h, "Mine");
        // Without a file it's what the piece is called.
        click(&mut h, "Mine");
        type_name(&mut h, "Lotus");
        h.key_press(Key::Enter);
        until(&mut h, "renamed", |a| a.title() == "Lotus");
        save_as(&mut h, "Lotus");
        new_piece(&mut h, "Rose");
        save_as(&mut h, "Rose");
        // Another project's name is refused, with the reason.
        h.state_mut().ask_name();
        h.run_steps(2);
        type_name(&mut h, "Lotus");
        h.key_press(Key::Enter);
        h.run_steps(3);
        assert!(
            h.query_by_label_contains("already a project called Lotus")
                .is_some()
        );
        type_name(&mut h, "Lotus wreath");
        h.key_press(Key::Enter);
        h.run_steps(3);
        assert_eq!(h.state().title(), "Lotus wreath");
        assert_eq!(projects(&h), ["Lotus", "Lotus wreath"]);
        assert!(!h.state().unsaved(), "the file has it all");
    }

    #[test]
    fn a_newer_file_is_only_looked_at() {
        let mut h = window();
        let path = at(&h, "Future");
        let bytes = io::save_project(&path, None, &small(), &Sources::new()).unwrap();
        h.state_mut().enter(Opening {
            newer: true,
            file: Some(ProjectFile {
                path: path.clone(),
                bytes: bytes.clone(),
            }),
            clean: true,
            ..Opening::made(small())
        });
        h.run_steps(2);
        assert!(h.query_by_label("to look at only").is_some());
        let before = Arc::clone(&h.state().doc.project);
        let app = h.state_mut();
        app.send_edit(Edit::Shuffle { salt: 3 });
        app.save();
        app.save_as();
        app.export_sheets();
        for _ in 0..20 {
            h.step();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(Arc::ptr_eq(&h.state().doc.project, &before));
        assert!(h.state().work.asking.is_none());
        assert_eq!(super::tests::bytes(&path), bytes);
        assert!(h.state().notices.last().contains("Update LL Studio"));
    }

    #[test]
    fn each_piece_exports_to_a_folder_of_its_own() {
        let mut h = window();
        let ornament = || new_document(1, 80, Style::Ornament, false, Wood::PLY);
        let export = |h: &mut Window| {
            until(h, "checked", |a| {
                a.eval
                    .as_ref()
                    .is_some_and(|(rev, lod, _)| *rev == a.rev && *lod == ll_engine::key::Lod::Full)
            });
            h.state_mut().notices.clear();
            h.state_mut().export_sheets();
            until(h, "exported", |a| a.notices.last().starts_with("Exported"));
        };
        h.state_mut().open_piece(Opening::made(ornament()));
        let first = h.state().title();
        export(&mut h);
        let dir = PathBuf::from(&h.state().export_dir);
        let sheet = |t: &str| dir.join(t).join("01_ornaments.svg");
        let before = bytes(&sheet(&first));
        // Never saved, so nothing but its folder says the name is taken.
        h.state_mut().open_piece(Opening::made(ornament()));
        h.run_steps(3);
        click(&mut h, "Don't save");
        let second = h.state().title();
        assert_ne!(first, second);
        h.state_mut().copies = 4;
        export(&mut h);
        assert_ne!(bytes(&sheet(&second)), before, "four of them");
        assert_eq!(
            bytes(&sheet(&first)),
            before,
            "the first's are as they were"
        );
        // Fewer sheets the next time: the ones left over go.
        h.state_mut().copies = 60;
        export(&mut h);
        let more = dir.join(&second).join("02_ornaments.svg");
        assert!(io::exists(&more));
        h.state_mut().copies = 1;
        export(&mut h);
        assert!(!io::exists(&more), "{:?}", h.state().exported);
    }

    #[test]
    fn printed_parts_go_in_the_pieces_folder() {
        let mut h = window();
        let mut doc = new_document(3, 120, Style::Lace, false, Wood::PLY);
        let mut project = (*doc.project).clone();
        let mut piece = (*project.piece).clone();
        piece.make.backlit = true;
        piece.make.printed_diffuser = true;
        project.piece = Arc::new(piece);
        doc.project = Arc::new(project);
        h.state_mut().open_piece(Opening::made(doc));
        until(&mut h, "checked", |a| {
            a.eval
                .as_ref()
                .is_some_and(|(rev, lod, _)| *rev == a.rev && *lod == ll_engine::key::Lod::Full)
        });
        h.state_mut().export_sheets();
        until(&mut h, "exported", |a| {
            a.notices.last().starts_with("Exported")
        });
        let dir = PathBuf::from(&h.state().export_dir);
        for name in ["diffuser.3mf", "diffuser.stl"] {
            assert!(io::exists(&dir.join(h.state().title()).join(name)));
            assert!(!io::exists(&dir.join(name)), "{name} is loose");
        }
    }

    #[test]
    fn a_file_that_cant_be_opened_costs_nothing() {
        let mut h = window();
        new_piece(&mut h, "Mine");
        h.state_mut().open();
        h.run_steps(2);
        h.get_by_label("Or its path").type_text("/nowhere/X.llproj");
        h.run_steps(2);
        h.key_press(Key::Enter);
        h.run_steps(3);
        assert!(h.state().notices.last().contains("Couldn't read"));
        assert_eq!(h.state().title(), "Mine");
        assert!(h.query_by_label("Open a project").is_some(), "to try again");
    }
}
