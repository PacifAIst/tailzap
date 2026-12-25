// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The voices, as the browser's sound thread uses them. See `web/voice.js`.

use tz_wire::voice::Voice;
use wasm_bindgen::prelude::*;

/// The largest block that a browser hands over at once. Today it is always 128.
const MOST: usize = 2_048;

/// One voice, and the samples that it works on.
#[wasm_bindgen]
pub struct Mouth {
    changer: crate::Changer,
    samples: Vec<f32>,
}

#[wasm_bindgen]
impl Mouth {
    /// Prepares the voice with this number. `rate` is the number of samples per second.
    #[wasm_bindgen(constructor)]
    #[must_use]
    pub fn new(voice: u8, rate: f32) -> Self {
        let voice = Voice::from_number(voice).unwrap_or(Voice::Echo);
        Self {
            changer: crate::Changer::new(voice, rate),
            samples: vec![0.0; MOST],
        }
    }

    /// Where the samples are in memory. The page writes them there, and reads them again.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn samples(&self) -> *const f32 {
        self.samples.as_ptr()
    }

    /// Changes the first `count` samples.
    pub fn change(&mut self, count: usize) {
        self.changer.change(&mut self.samples[..count.min(MOST)]);
    }
}
