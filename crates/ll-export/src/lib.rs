//! LL Studio byte producers: SVG writer and linter, laser-software adapters, assembly sheet, BOM and built-in profiles (pure).
//!
//! See `docs/ARCHITECTURE.md` §1. Nothing here touches files: callers write the
//! returned bytes (the IO thread in the app, `ll-cli` on the command line).

pub mod adapter;
pub mod assembly;
pub mod bom;
pub mod builtins;
pub mod gcode;
pub mod lbrn2;
pub mod order;
pub mod shapes;
pub mod svg;
pub mod testcut;
pub mod time;
