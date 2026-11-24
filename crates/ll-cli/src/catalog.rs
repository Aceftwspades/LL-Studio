//! The profile catalog for this run: built-ins with the user's profiles
//! layered on top (a user profile replaces the built-in with the same id).
//! Loaded once. Tests never read the user's folder.

use ll_export::builtins::{Builtins, builtins};
use ll_io::user_profiles::{Problem, load};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::OnceLock;

/// Built-ins plus user profiles.
pub(crate) struct Catalog {
    /// The merged profiles.
    pub(crate) profiles: Builtins,
    /// The user profile directory, if one could be found.
    pub(crate) dir: Option<PathBuf>,
    /// Ids that come from the user's folder.
    pub(crate) user_ids: BTreeSet<String>,
    /// User files that were skipped.
    pub(crate) problems: Vec<Problem>,
}

fn build() -> Result<Catalog, String> {
    let mut profiles = builtins().map_err(|e| e.to_string())?;
    let dir = if cfg!(test) {
        None
    } else {
        crate::out::profile_dir()
    };
    let mut user_ids = BTreeSet::new();
    let mut problems = Vec::new();
    if let Some(d) = &dir {
        let u = load(d);
        user_ids.extend(u.machines.iter().map(|m| m.id.clone()));
        user_ids.extend(u.materials.iter().map(|m| m.id.clone()));
        user_ids.extend(u.stocks.iter().map(|s| s.id.clone()));
        profiles.overlay(&u.machines, &u.materials, &u.stocks);
        problems = u.problems;
    }
    Ok(Catalog {
        profiles,
        dir,
        user_ids,
        problems,
    })
}

/// The catalog (loaded on first use).
pub(crate) fn get() -> Result<&'static Catalog, String> {
    static CATALOG: OnceLock<Result<Catalog, String>> = OnceLock::new();
    CATALOG.get_or_init(build).as_ref().map_err(Clone::clone)
}
