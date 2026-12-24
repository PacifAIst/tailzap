//! Everything 3D in tailzap: the eight splashes, and the twelve things to wear.
//!
//! No model files. Every figure is made of soft shapes (`shape`), like modelling clay, and turned
//! into triangles once (`mesh`). `figure` and `outfit` have the figures. `scene` says how splashes
//! move, and `wear` where things sit on a head. `painter` draws, for `stage` (the canvas over the
//! picture) and `portrait` (the camera picture itself).

mod figure;
mod math;
mod mesh;
mod outfit;
mod painter;
mod portrait;
mod scene;
mod shape;
mod stage;
mod wear;

pub use portrait::Portrait;
pub use scene::{SECONDS, Splash};
pub use stage::Stage;
pub use wear::{Item, Place};
