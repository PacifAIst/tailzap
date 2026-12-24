//! Finds a face in the camera picture and follows it.
//!
//! Two small networks do the seeing: one finds a face anywhere in the picture (`find`), the other
//! finds 468 points on it (`track`). Both are Google's, from `MediaPipe`, and are read from the
//! original files (`model`) and run by a small engine that can do just what they need (`net`). From
//! the points follows where the head is (`pose`).
//!
//! Everything happens in this browser. Nothing about a face is stored or sent.

mod average;
#[cfg(target_arch = "wasm32")]
mod browser;
mod cut;
mod find;
mod lanes;
mod model;
mod net;
mod pose;
mod smooth;
mod track;

pub use track::Tracker;

/// Finds faces in a whole picture.
const DETECT: &[u8] = include_bytes!("../models/detect.tflite");
/// Finds 468 points of one face in a picture that is cut out around it.
const LANDMARK: &[u8] = include_bytes!("../models/landmark.tflite");
