//! LL Studio data model: project, profiles, issues, edits, units, ids, canonical
//! encoding, RNG and format versions (pure).
//!
//! See `docs/ARCHITECTURE.md` §1 and §3. Nothing here touches files, the clock
//! or the environment.

pub mod again;
pub mod calibration;
pub mod canon;
pub mod drawing;
pub mod edit;
pub mod format;
pub mod geo;
pub mod history;
pub mod ids;
pub mod imported;
pub mod issue;
pub mod join;
pub mod led;
pub mod offcut;
pub mod profiles;
pub mod project;
pub mod recipe;
pub mod rng;
pub mod units;
pub mod words;
