// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Everything that tailzap draws: the eight splashes, the twelve things to wear, and the eight
//! backdrops.
//!
//! There are no model files. Every figure is made of soft shapes (`shape`), like modelling clay, and
//! turned into triangles once (`mesh`). `figure` and `outfit` have the figures, and `light` everything
//! that shines or flutters around them. `scene` says how splashes move, and `wear` where things sit on
//! a head. `backdrop` has what can be behind a person. `painter` draws, for `stage` (the canvas over
//! the picture) and `portrait` (the camera picture itself).

mod backdrop;
mod figure;
mod light;
mod math;
mod mesh;
mod outfit;
mod painter;
mod portrait;
mod scene;
mod shape;
mod stage;
mod wear;

pub use backdrop::Backdrop;
pub use portrait::{Change, Portrait};
pub use scene::{SECONDS, Splash};
pub use stage::Stage;
pub use wear::{Item, Place};
