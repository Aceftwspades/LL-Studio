//! LL Studio pipeline runtime: stage graph, keys, cache, coordinator, document and undo (threads, no filesystem, environment or clock).
//!
//! See `docs/ARCHITECTURE.md` §4–§7. Time arrives as `Tick` messages; the engine
//! never reads a clock, the filesystem or the environment.

pub mod backlight;
pub mod backlit;
pub mod baffles;
pub mod boxes;
pub mod byo;
pub mod cache;
pub mod combs;
pub mod coordinator;
pub mod coupons;
pub mod document;
pub mod export;
pub mod filament;
pub mod fingerprint;
pub mod frame_print;
pub mod front_ring;
pub mod hanger;
pub mod inlay;
pub mod jig;
pub mod key;
pub mod lamp;
pub mod names;
pub mod pipeline;
mod places;
pub mod print_check;
pub mod puzzle;
pub mod relief;
pub mod scene;
mod shore;
pub mod sign;
pub mod soundwave;
pub mod stages;
pub mod starmap;
pub mod stock;
pub mod streetmap;
pub mod tiles;
pub mod wled;
