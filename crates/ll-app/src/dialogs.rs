//! The system's own file dialogs on macOS and Windows (UI_DESIGN §4.10).
//!
//! A dialog opens over the window (a sheet on a Mac) and is waited for on a
//! thread of its own, so the window keeps drawing and autosaving behind it.
//! Elsewhere, and in tests, there are none ([`SYSTEM`]): the app's own
//! windows take a typed path.

use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

/// Whether this system's dialogs are used.
pub(crate) const SYSTEM: bool = cfg!(all(any(windows, target_os = "macos"), not(test)));

/// What to ask for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Ask {
    /// A file to open: what it is, and its extensions.
    Open(&'static str, &'static [&'static str]),
    /// Several files to open.
    OpenMany(&'static str, &'static [&'static str]),
    /// A folder.
    Folder,
    /// Where to save a new file: what it is, its extension and its name. The
    /// system asks before replacing a file.
    Save(&'static str, &'static str, String),
}

/// Shows a dialog over the window `parent`, starting in the folder `start`
/// (`None`: where the last one was). The paths chosen arrive on the receiver
/// (none: cancelled), and the window is redrawn then.
#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn show(
    ask: &Ask,
    title: &str,
    start: Option<&Path>,
    parent: &eframe::Frame,
    ctx: &egui::Context,
) -> Option<Receiver<Vec<PathBuf>>> {
    use std::future::Future;
    use std::pin::Pin;
    if !SYSTEM {
        return None;
    }
    let mut d = rfd::AsyncFileDialog::new()
        .set_title(title)
        .set_parent(parent);
    if let Some(dir) = start {
        d = d.set_directory(dir);
    }
    // The dialog is made here, on the window's thread, as macOS needs; only
    // the waiting happens elsewhere.
    let one = |f: Option<rfd::FileHandle>| -> Vec<PathBuf> {
        f.iter().map(|h| h.path().to_path_buf()).collect()
    };
    let chosen: Pin<Box<dyn Future<Output = Vec<PathBuf>> + Send>> = match ask {
        Ask::Open(_, []) => {
            // Any file (an empty filter would grey them all out).
            let f = d.pick_file();
            Box::pin(async move { one(f.await) })
        }
        Ask::Open(what, extensions) => {
            let f = d.add_filter(*what, extensions).pick_file();
            Box::pin(async move { one(f.await) })
        }
        Ask::OpenMany(what, extensions) => {
            let f = d.add_filter(*what, extensions).pick_files();
            Box::pin(async move {
                f.await
                    .unwrap_or_default()
                    .iter()
                    .map(|h| h.path().to_path_buf())
                    .collect()
            })
        }
        Ask::Folder => {
            let f = d.set_can_create_directories(true).pick_folder();
            Box::pin(async move { one(f.await) })
        }
        Ask::Save(what, extension, name) => {
            let f = d
                .set_can_create_directories(true)
                .add_filter(*what, &[*extension])
                .set_file_name(format!("{name}.{extension}"))
                .save_file();
            Box::pin(async move { one(f.await) })
        }
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        // Fails only when the window is gone.
        let _ignored = tx.send(pollster::block_on(chosen));
        ctx.request_repaint();
    });
    Some(rx)
}

/// There are no system dialogs here.
#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn show(
    _ask: &Ask,
    _title: &str,
    _start: Option<&Path>,
    _parent: &eframe::Frame,
    _ctx: &egui::Context,
) -> Option<Receiver<Vec<PathBuf>>> {
    None
}
