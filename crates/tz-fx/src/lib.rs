//! The 3D splashes of tailzap: hearts, clapping hands, OK, a star, an angry face, our icon, a smile
//! and goodbye.
//!
//! No model files. Every figure is made of soft shapes (`shape`), like modelling clay, and turned
//! into triangles once (`mesh`). `figure` has the figures, `scene` says how they move, and `stage`
//! draws them.

mod figure;
mod math;
mod mesh;
mod scene;
mod shape;
mod stage;

pub use scene::{SECONDS, Splash};
pub use stage::Stage;
