// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The sounds of the splashes and of the zap. The browser's own synthesizer plays them, so there is
//! nothing to load.

use std::cell::Cell;

use tz_fx::Splash;
use web_sys::{
    AudioBuffer, AudioContext, AudioScheduledSourceNode, BiquadFilterType, GainNode, OscillatorType,
};

use crate::dom::Result;

/// Quieter than the voices of the two people.
const VOLUME: f32 = 0.25;
/// About one second of noise.
const NOISE: u32 = 48_000;
/// As good as silent. The synthesizer can't fade to zero.
const SILENT: f32 = 0.0001;

#[derive(Clone, Copy)]
pub enum Voice {
    /// A plain, soft tone.
    Soft,
    /// A little brighter, like a small bell.
    Round,
    /// A buzz.
    Rough,
    /// Noise around a pitch, like a clap or steam.
    Air,
}

use Voice::{Air, Rough, Round, Soft};

/// When a note starts, how long it takes to fade out (both in seconds), its voice, from which pitch
/// to which it glides (in hertz), and how loud it starts.
pub type Note = (f64, f64, Voice, f32, f32, f32);

/// The bolt strikes twice and buzzes. Hard to miss, but nothing to be afraid of.
pub const ZAP: &[Note] = &[
    (0.00, 0.20, Rough, 2_400.0, 160.0, 0.9),
    (0.00, 0.22, Air, 5_200.0, 900.0, 1.8),
    (0.17, 0.24, Rough, 2_900.0, 120.0, 1.0),
    (0.17, 0.30, Air, 4_600.0, 700.0, 1.8),
    (0.40, 0.42, Rough, 120.0, 92.0, 0.9),
    (0.42, 0.40, Round, 240.0, 184.0, 0.6),
];

/// The click of a camera, when someone takes a picture of the call.
pub const CLICK: &[Note] = &[
    (0.00, 0.06, Air, 5_200.0, 2_600.0, 2.2),
    (0.09, 0.08, Air, 3_400.0, 1_500.0, 2.0),
];

/// The notes follow the movements in `tz-fx/src/scene.rs`.
pub fn score(splash: Splash) -> &'static [Note] {
    match splash {
        // Two heartbeats of two beats each. Then the heart bursts, and small ones fly away.
        Splash::Hearts => &[
            (0.08, 0.30, Soft, 440.0, 880.0, 0.4),
            (0.46, 0.18, Round, 170.0, 80.0, 1.2),
            (0.66, 0.22, Round, 140.0, 64.0, 1.2),
            (1.06, 0.18, Round, 180.0, 84.0, 1.2),
            (1.26, 0.22, Round, 150.0, 66.0, 1.2),
            (1.62, 0.12, Air, 2_600.0, 900.0, 1.8),
            (1.62, 0.36, Soft, 988.0, 1_976.0, 0.5),
            (1.68, 0.30, Soft, 1_319.0, 2_637.0, 0.4),
        ],
        // Six claps, exactly when the hands meet.
        Splash::Clap => &[
            (0.28, 0.10, Air, 1_900.0, 900.0, 2.6),
            (0.52, 0.10, Air, 1_700.0, 900.0, 2.4),
            (0.76, 0.10, Air, 2_000.0, 950.0, 2.6),
            (1.00, 0.10, Air, 1_750.0, 900.0, 2.4),
            (1.24, 0.10, Air, 2_100.0, 950.0, 2.6),
            (1.48, 0.14, Air, 2_200.0, 950.0, 2.9),
        ],
        // The hand swings in, and the ring of its fingers rings.
        Splash::Fine => &[
            (0.04, 0.40, Air, 500.0, 2_200.0, 0.9),
            (0.50, 0.25, Round, 1_047.0, 1_047.0, 0.8),
            (0.50, 1.10, Soft, 2_093.0, 2_093.0, 0.6),
            (0.58, 1.10, Soft, 3_136.0, 3_136.0, 0.4),
            (0.95, 0.18, Round, 1_319.0, 1_319.0, 0.4),
            (1.25, 0.40, Round, 1_568.0, 1_568.0, 0.4),
        ],
        // It flies in, hits, climbs, and shines with a chord.
        Splash::Star => &[
            (0.00, 0.42, Air, 700.0, 4_200.0, 1.0),
            (0.42, 0.30, Round, 1_047.0, 1_047.0, 0.8),
            (0.56, 0.20, Soft, 1_319.0, 1_319.0, 0.5),
            (0.70, 0.20, Soft, 1_568.0, 1_568.0, 0.5),
            (0.84, 0.20, Soft, 1_760.0, 1_760.0, 0.5),
            (1.00, 0.90, Round, 2_093.0, 2_093.0, 0.5),
            (1.00, 0.90, Soft, 2_637.0, 2_637.0, 0.4),
            (1.06, 0.85, Soft, 3_136.0, 3_136.0, 0.3),
        ],
        // A growl that gets louder and higher, a fire, steam, and the explosion.
        Splash::Angry => &[
            (0.10, 0.50, Rough, 82.0, 104.0, 0.5),
            (0.45, 0.55, Rough, 98.0, 147.0, 0.6),
            (0.85, 0.72, Rough, 131.0, 262.0, 0.7),
            (0.60, 0.95, Air, 4_600.0, 7_600.0, 0.9),
            (1.55, 0.40, Air, 1_400.0, 130.0, 3.4),
            (1.55, 0.42, Rough, 98.0, 38.0, 1.1),
        ],
        // The tail whips up, and the bolt strikes three times.
        Splash::Zap => &[
            (0.03, 0.34, Round, 180.0, 620.0, 0.7),
            (0.50, 0.20, Rough, 2_600.0, 110.0, 0.7),
            (0.50, 0.34, Air, 4_800.0, 700.0, 1.6),
            (0.85, 0.18, Rough, 2_200.0, 120.0, 0.6),
            (0.85, 0.30, Air, 4_200.0, 800.0, 1.4),
            (1.20, 0.24, Rough, 3_000.0, 90.0, 0.8),
            (1.20, 0.44, Air, 5_200.0, 600.0, 1.7),
            (1.64, 0.30, Round, 420.0, 1_300.0, 0.5),
        ],
        // Three bounces, a giggle, and a jump.
        Splash::Smile => &[
            (0.28, 0.24, Round, 210.0, 560.0, 1.0),
            (0.61, 0.16, Round, 300.0, 680.0, 0.7),
            (0.81, 0.11, Round, 380.0, 760.0, 0.5),
            (0.95, 0.09, Soft, 880.0, 1_050.0, 0.6),
            (1.07, 0.09, Soft, 930.0, 1_110.0, 0.6),
            (1.19, 0.09, Soft, 880.0, 1_050.0, 0.6),
            (1.31, 0.12, Soft, 990.0, 1_250.0, 0.6),
            (1.62, 0.32, Round, 260.0, 1_200.0, 0.9),
        ],
        // Bye, bye.
        Splash::Bye => &[
            (0.34, 0.30, Round, 784.0, 760.0, 0.8),
            (0.62, 0.40, Round, 587.0, 570.0, 0.8),
            (1.04, 0.30, Soft, 784.0, 760.0, 0.5),
            (1.32, 0.55, Soft, 587.0, 570.0, 0.5),
        ],
    }
}

pub struct Speaker {
    context: AudioContext,
    out: GainNode,
    noise: AudioBuffer,
    /// When the last note ends.
    until: Cell<f64>,
}

impl Speaker {
    pub fn new() -> Result<Self> {
        let context = AudioContext::new()?;
        let out = context.create_gain()?;
        out.gain().set_value(VOLUME);
        // Many splashes at once must not hurt anyone's ears.
        let limit = context.create_dynamics_compressor()?;
        out.connect_with_audio_node(&limit)?;
        limit.connect_with_audio_node(&context.destination())?;

        let mut state = 1_u32;
        let samples: Vec<f32> = (0..NOISE)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                let [any, ..] = state.to_le_bytes();
                f32::from(any) / 127.5 - 1.0
            })
            .collect();
        let noise = context.create_buffer(1, NOISE, context.sample_rate())?;
        noise.copy_to_channel(&samples, 0)?;
        Ok(Self {
            context,
            out,
            noise,
            until: Cell::new(0.0),
        })
    }

    /// Plays some notes.
    pub fn play(&self, notes: &[Note]) -> Result {
        // It sleeps between two sounds.
        let _ = self.context.resume()?;
        let start = self.context.current_time();
        let end = notes.iter().map(|note| note.0 + note.1).fold(0.0, f64::max);
        self.until.set(self.until.get().max(start + end));
        notes.iter().try_for_each(|note| self.note(note, start))
    }

    /// Saves power until the next sound. Call this every second or so.
    pub fn rest(&self) {
        if self.context.current_time() > self.until.get() + 0.2 {
            let _ = self.context.suspend();
        }
    }

    fn note(&self, &(at, long, voice, from, to, loud): &Note, start: f64) -> Result {
        let (start, end) = (start + at, start + at + long);
        let volume = self.context.create_gain()?;
        let fade = volume.gain();
        fade.set_value_at_time(SILENT, start)?;
        fade.exponential_ramp_to_value_at_time(loud, start + 0.006)?;
        fade.exponential_ramp_to_value_at_time(SILENT, end)?;
        volume.connect_with_audio_node(&self.out)?;

        let (source, pitch): (AudioScheduledSourceNode, _) = if let Air = voice {
            let source = self.context.create_buffer_source()?;
            source.set_buffer(Some(&self.noise));
            let filter = self.context.create_biquad_filter()?;
            filter.set_type(BiquadFilterType::Bandpass);
            source.connect_with_audio_node(&filter)?;
            filter.connect_with_audio_node(&volume)?;
            (source.into(), filter.frequency())
        } else {
            let source = self.context.create_oscillator()?;
            source.set_type(match voice {
                Round => OscillatorType::Triangle,
                Rough => OscillatorType::Sawtooth,
                Soft | Air => OscillatorType::Sine,
            });
            source.connect_with_audio_node(&volume)?;
            let pitch = source.frequency();
            (source.into(), pitch)
        };
        pitch.set_value_at_time(from, start)?;
        pitch.exponential_ramp_to_value_at_time(to, end)?;
        source.start_with_when(start)?;
        source.stop_with_when(end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_ends_with_its_splash() {
        for splash in Splash::ALL {
            let notes = score(splash);
            assert!(!notes.is_empty());
            for (at, long, _, from, to, loud) in notes {
                assert!(at + long <= f64::from(tz_fx::SECONDS), "{splash:?} at {at}");
                assert!(*long > 0.05 && *from > 0.0 && *to > 0.0 && *loud > SILENT);
            }
        }
    }
}
