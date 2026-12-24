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

/// The notes follow the movements in `tz-fx/src/scene.rs`.
pub fn score(splash: Splash) -> &'static [Note] {
    match splash {
        // Two heartbeats, and the small hearts rise.
        Splash::Hearts => &[
            (0.50, 0.22, Round, 210.0, 90.0, 1.0),
            (0.90, 0.26, Round, 190.0, 80.0, 1.0),
            (0.20, 0.35, Soft, 659.0, 670.0, 0.35),
            (0.66, 0.35, Soft, 784.0, 797.0, 0.35),
            (1.12, 0.35, Soft, 1047.0, 1064.0, 0.35),
            (1.40, 0.50, Soft, 1319.0, 1340.0, 0.35),
        ],
        // Five claps, exactly when the hands meet.
        Splash::Clap => &[
            (0.35, 0.10, Air, 1900.0, 900.0, 2.6),
            (0.65, 0.10, Air, 1700.0, 900.0, 2.4),
            (0.95, 0.10, Air, 2000.0, 950.0, 2.6),
            (1.25, 0.10, Air, 1750.0, 900.0, 2.4),
            (1.55, 0.14, Air, 2100.0, 950.0, 2.8),
        ],
        // Yes!
        Splash::Fine => &[
            (0.40, 0.18, Round, 784.0, 784.0, 0.8),
            (0.56, 0.55, Round, 1175.0, 1175.0, 0.8),
        ],
        // Faster steps while it spins, and a chord when it shines.
        Splash::Star => &[
            (0.08, 0.22, Soft, 1047.0, 1047.0, 0.5),
            (0.26, 0.22, Soft, 1175.0, 1175.0, 0.5),
            (0.44, 0.22, Soft, 1319.0, 1319.0, 0.5),
            (0.62, 0.22, Soft, 1568.0, 1568.0, 0.5),
            (0.80, 0.22, Soft, 1760.0, 1760.0, 0.5),
            (1.25, 0.85, Round, 2093.0, 2093.0, 0.5),
            (1.25, 0.85, Soft, 2637.0, 2637.0, 0.35),
            (1.31, 0.80, Soft, 3136.0, 3136.0, 0.3),
        ],
        // A growl that gets louder and higher, then steam.
        Splash::Angry => &[
            (0.20, 0.50, Rough, 82.0, 104.0, 0.5),
            (0.50, 0.55, Rough, 98.0, 147.0, 0.6),
            (0.80, 0.70, Rough, 131.0, 196.0, 0.6),
            (0.78, 0.35, Air, 5200.0, 6400.0, 0.9),
            (1.05, 0.70, Air, 5600.0, 7600.0, 1.1),
        ],
        // The tail swings up, and the bolt strikes.
        Splash::Zap => &[
            (0.05, 0.40, Round, 180.0, 520.0, 0.7),
            (0.88, 0.22, Rough, 2600.0, 110.0, 0.7),
            (0.93, 0.30, Rough, 1700.0, 70.0, 0.5),
            (0.88, 0.45, Air, 4200.0, 700.0, 1.4),
        ],
        // Three bounces, and a giggle.
        Splash::Smile => &[
            (0.34, 0.26, Round, 230.0, 560.0, 1.0),
            (0.78, 0.18, Round, 300.0, 680.0, 0.7),
            (1.06, 0.12, Round, 380.0, 760.0, 0.5),
            (1.24, 0.10, Soft, 880.0, 1050.0, 0.6),
            (1.38, 0.10, Soft, 930.0, 1110.0, 0.6),
            (1.52, 0.18, Soft, 990.0, 1250.0, 0.6),
        ],
        // Bye, bye.
        Splash::Bye => &[
            (0.42, 0.30, Round, 784.0, 760.0, 0.8),
            (0.74, 0.40, Round, 587.0, 570.0, 0.8),
            (1.14, 0.30, Soft, 784.0, 760.0, 0.4),
            (1.46, 0.55, Soft, 587.0, 570.0, 0.4),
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
