// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Four other voices, made while you speak.
//!
//! High and deep move every sound up or down (`shift`). The robot says everything at the same pitch
//! (`robot`). The echo comes from far away (`echo`).
//!
//! It runs in the browser's sound thread, in blocks of a few milliseconds, and asks for no memory
//! while it works. The voice is changed before it is encrypted. That is for fun: people who know you
//! may still recognise you.

mod echo;
mod fourier;
mod robot;
mod shift;

#[cfg(target_arch = "wasm32")]
mod browser;

use tz_wire::voice::Voice;

use echo::Echo;
use robot::Robot;
use shift::Shift;

enum Work {
    Shift(Shift),
    Robot(Box<Robot>),
    Echo(Echo),
}

/// Changes sound into another voice.
pub struct Changer(Work);

impl Changer {
    /// Prepares a voice. `rate` is the number of samples per second.
    #[must_use]
    pub fn new(voice: Voice, rate: f32) -> Self {
        Self(match voice {
            Voice::High => Work::Shift(Shift::new(rate, 1.58)),
            Voice::Deep => Work::Shift(Shift::new(rate, 0.7)),
            Voice::Robot => Work::Robot(Box::new(Robot::new(rate))),
            Voice::Echo => Work::Echo(Echo::new(rate)),
        })
    }

    /// Changes the next samples in place.
    pub fn change(&mut self, samples: &mut [f32]) {
        for sample in samples {
            let new = match &mut self.0 {
                Work::Shift(shift) => shift.next(*sample),
                Work::Robot(robot) => robot.next(*sample),
                Work::Echo(echo) => echo.next(*sample),
            };
            *sample = soft(new);
        }
    }
}

/// Never louder than 1, and round instead of cut off.
fn soft(sample: f32) -> f32 {
    if sample.abs() < 0.6 {
        sample
    } else {
        sample.signum() * (0.6 + 0.4 * ((sample.abs() - 0.6) / 0.4).tanh())
    }
}

/// How many samples there are in this many seconds.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a fraction of a second has few samples"
)]
fn samples(seconds: f32, rate: f32) -> usize {
    (seconds * rate).round() as usize
}

/// A number of samples, for calculations.
#[allow(clippy::cast_precision_loss, reason = "less than a second of sound")]
fn long(count: usize) -> f32 {
    count as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    /// A made-up voice: pulses at a pitch that wanders a little, through three resonances like those
    /// of an open mouth.
    pub(crate) fn voice(pitch: f32, seconds: f32) -> Vec<f32> {
        let mut phase = 0.0;
        let mut state = [[0.0_f32; 2]; 3];
        let formants = [(700.0, 90.0), (1_220.0, 110.0), (2_600.0, 170.0)];
        (0..samples(seconds, RATE))
            .map(|n| {
                let now = long(n) / RATE;
                phase += pitch * (1.0 + 0.015 * (now * 31.0).sin()) / RATE;
                let pulse = if phase >= 1.0 { 1.0 } else { 0.0 };
                phase = phase.fract();
                let sum: f32 = formants
                    .iter()
                    .zip(&mut state)
                    .map(|((middle, width), [one, two])| {
                        let r = (-std::f32::consts::PI * width / RATE).exp();
                        let next = pulse
                            + 2.0 * r * (std::f32::consts::TAU * middle / RATE).cos() * *one
                            - r * r * *two;
                        (*two, *one) = (*one, next);
                        next
                    })
                    .sum();
                sum * 0.05
            })
            .collect()
    }

    /// The pitch in the middle of some sound: the time after which it looks most like itself.
    fn pitch(sound: &[f32]) -> f32 {
        let part = &sound[sound.len() / 2..][..8_192];
        let like = |lag: usize| -> f32 {
            let (a, b) = (&part[..4_096], &part[lag..lag + 4_096]);
            let both: f32 = a.iter().zip(b).map(|(a, b)| a * b).sum();
            let power = |s: &[f32]| s.iter().map(|x| x * x).sum::<f32>();
            both / (power(a) * power(b)).sqrt().max(1e-9)
        };
        let best = (120..1_000).map(like).fold(0.0, f32::max);
        // The first one that is almost as good, because two periods look alike too.
        let lag = (120..1_000)
            .find(|lag| {
                like(*lag) > 0.93 * best
                    && like(*lag) >= like(lag - 1)
                    && like(*lag) >= like(lag + 1)
            })
            .unwrap();
        RATE / long(lag)
    }

    fn loudness(sound: &[f32]) -> f32 {
        let part = &sound[sound.len() / 3..];
        (part.iter().map(|x| x * x).sum::<f32>() / long(part.len())).sqrt()
    }

    fn changed(voice: Voice, sound: &[f32]) -> Vec<f32> {
        let mut changer = Changer::new(voice, RATE);
        let mut out = sound.to_vec();
        for block in out.chunks_mut(128) {
            changer.change(block);
        }
        out
    }

    #[test]
    fn high_is_higher_and_deep_is_deeper() {
        for own in [105.0, 140.0, 210.0] {
            let sound = voice(own, 1.5);
            for (kind, times) in [(Voice::High, 1.58), (Voice::Deep, 0.7)] {
                let new = pitch(&changed(kind, &sound));
                assert!(
                    (new / own / times - 1.0).abs() < 0.04,
                    "{kind:?}: {own} became {new}"
                );
            }
        }
    }

    #[test]
    fn a_robot_has_one_pitch() {
        for own in [105.0, 140.0, 210.0] {
            let new = pitch(&changed(Voice::Robot, &voice(own, 1.5)));
            assert!((new - robot::PITCH).abs() < 2.0, "{own} became {new}");
        }
    }

    #[test]
    fn every_voice_is_about_as_loud_as_the_own_one() {
        for own in [105.0, 210.0] {
            let sound = voice(own, 1.5);
            for kind in Voice::ALL {
                let times = loudness(&changed(kind, &sound)) / loudness(&sound);
                assert!((0.6..1.7).contains(&times), "{kind:?}: {times} times");
            }
        }
    }

    #[test]
    fn nothing_clicks() {
        let sound = voice(140.0, 2.0);
        let step = |sound: &[f32]| {
            sound[9_600..]
                .windows(2)
                .map(|two| (two[1] - two[0]).abs())
                .fold(0.0, f32::max)
        };
        for kind in [Voice::High, Voice::Deep, Voice::Echo] {
            let new = step(&changed(kind, &sound));
            assert!(new < 2.2 * step(&sound), "{kind:?}: {new}");
        }
    }

    #[test]
    fn silence_stays_silent_and_noise_stays_in_bounds() {
        for kind in Voice::ALL {
            assert!(
                changed(kind, &vec![0.0; 9_600])
                    .iter()
                    .all(|x| x.abs() < 1e-6)
            );
            let mut n = 1_u32;
            let noise: Vec<f32> = (0..48_000)
                .map(|_| {
                    n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    f32::from(n.to_le_bytes()[3]) / 127.5 - 1.0
                })
                .collect();
            let loud = changed(kind, &noise);
            assert!(loud.iter().all(|x| x.is_finite() && x.abs() <= 1.0));
        }
    }

    #[test]
    fn a_pause_changes_nothing() {
        for own in [105.0, 210.0, 380.0] {
            let sound = voice(own, 1.5);
            let pause = vec![0.0; samples(3.0, RATE)];
            let all = [&sound[..], &pause, &sound, &pause, &sound].concat();
            for kind in Voice::ALL {
                let new = changed(kind, &all);
                let (first, last) = (&new[..sound.len()], &new[all.len() - sound.len()..]);
                let times = loudness(last) / loudness(first);
                assert!(
                    (0.9..1.1).contains(&times),
                    "{kind:?}: {times} times as loud after a pause"
                );
                let times = pitch(last) / pitch(first);
                assert!(
                    (0.96..1.04).contains(&times),
                    "{kind:?}: {times} times as high after a pause"
                );
            }
        }
    }

    #[test]
    fn other_sample_rates_work_too() {
        for rate in [8_000.0, 16_000.0, 24_000.0, 44_100.0, 96_000.0] {
            for kind in Voice::ALL {
                let mut changer = Changer::new(kind, rate);
                let mut sound: Vec<f32> = (0..samples(0.6, rate))
                    .map(|n| 0.3 * (std::f32::consts::TAU * 200.0 * long(n) / rate).sin())
                    .collect();
                sound
                    .chunks_mut(100)
                    .for_each(|block| changer.change(block));
                let loud = loudness(&sound);
                assert!((0.05..0.6).contains(&loud), "{kind:?} at {rate}: {loud}");
            }
        }
    }
}
