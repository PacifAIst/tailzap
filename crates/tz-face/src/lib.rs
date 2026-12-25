// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Looks at the camera picture: finds a face and follows it, and cuts people out of the picture.
//!
//! Three small networks do the seeing. One finds a face anywhere in the picture (`find`), one finds
//! 468 points on it (`track`), and one says which points of the picture belong to a person
//! (`person`). All are Google's, from `MediaPipe`, and are read from the original files (`model`)
//! and run by a small engine that can do just what they need (`net` and `graph`). From the points on
//! the face follows where the head is (`pose`).
//!
//! Everything happens in this browser. Nothing about a person is stored or sent.

mod average;
#[cfg(target_arch = "wasm32")]
mod browser;
mod cut;
mod find;
mod graph;
mod lanes;
mod model;
mod net;
mod person;
mod pose;
mod smooth;
mod track;

pub use person::Cutter;
pub use track::Tracker;

/// Finds faces in a whole picture.
#[cfg(test)]
const DETECT: &[u8] = include_bytes!("../models/detect.tflite");
/// Finds 468 points of one face in a picture that is cut out around it.
#[cfg(test)]
const LANDMARK: &[u8] = include_bytes!("../models/landmark.tflite");
