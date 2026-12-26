//! LL Studio geometry core: integer geometry, arrangement, offsets, composition, clean, finalize and validators (pure).
//!
//! See `docs/ARCHITECTURE.md` §1 for this crate's responsibilities.

pub mod arrange;
pub mod bridge;
pub mod compose;
pub mod finalize;
pub mod flatten;
pub mod geom;
pub mod hold;
mod moved;
pub mod ops;
pub mod raster;
mod square;
pub mod validate;
