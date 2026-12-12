//! LL Studio's print route (PLAN §9.2): printed parts and the files a
//! slicer opens. Pure: every function returns bytes or geometry, the shell
//! writes the files.
//!
//! - [`bambu`]: a Bambu project 3MF made from a generic one (Exports 1).
//! - [`bambu_settings`]: a Bambu project's settings, resolved from Bambu
//!   Studio's system presets.
//! - [`bond`]: the bond-test coupon's PLA and PETG tab pairs.
//! - [`catalogue`]: Bambu's filament colour catalogue, by name.
//! - [`comb`]: edge combs that hold a spaced stack by its edge.
//! - [`coupon`]: the print fit coupon's ply slots.
//! - [`dfm`]: what a slicer can't print well (thin walls, narrow gaps).
//! - [`diffuser`]: flat printed diffusers and their thickness coupon.
//! - [`estimate`]: grams and metres of filament, without slicing.
//! - [`frame`]: one-piece printed frames for small pieces.
//! - [`glb`]: binary glTF of the assembled piece, for 3D viewers.
//! - [`hardware`]: the fit coupon's magnet, insert and pin holes.
//! - [`jig`]: printed corners for the gluing jig.
//! - [`keyhole`]: the frame back's printed keyhole insert.
//! - [`pack`]: several parts on as few plates as they fit, in 45° turns.
//! - [`printer`]: printer and filament built-ins (the X2D).
//! - [`relief`]: a layered piece as one colour relief, a band per layer.
//! - [`stl`]: binary STL, one solid per file (the last resort, PLAN §9.2
//!   Exports 3).
//! - [`threemf`]: generic 3MF (core specification 1.3), several named,
//!   coloured parts in one file (Exports 2).

pub mod bambu;
pub mod bambu_settings;
pub mod bond;
pub mod catalogue;
pub mod comb;
pub mod coupon;
pub mod dfm;
pub mod diffuser;
pub mod estimate;
pub mod frame;
pub mod glb;
pub mod hardware;
pub mod jig;
pub mod keyhole;
pub mod pack;
pub mod printer;
pub mod relief;
pub mod stl;
pub mod threemf;

pub use threemf::{Part, ThreeMfError};
