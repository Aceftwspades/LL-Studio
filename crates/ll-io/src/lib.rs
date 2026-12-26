//! LL Studio IO: project files and migrations, recovery, user cache and profiles, shell state and atomic writes.
//!
//! The only library crate (besides the shells) that touches the filesystem
//! (ARCHITECTURE §1). File access is confined to [`atomic`].

pub mod atomic;
#[cfg(feature = "audio")]
pub mod audio;
pub mod bambu;
#[cfg(feature = "depth")]
pub mod depth;
pub mod dirs;
pub mod exports;
pub mod names;
pub mod offcuts;
pub mod osm;
pub mod photo;
pub mod project_file;
pub mod recovery;
#[cfg(feature = "depth")]
pub mod segment;
pub mod shelf;
pub mod slicer;
mod svg_doc;
pub mod svg_import;
pub mod svg_layers;
pub mod user_profiles;
pub mod when;
