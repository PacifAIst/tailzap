// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Runs the network that finds people.
//!
//! Its steps are more varied than those of the face networks, so this does one after the other, in
//! the order of the file. It uses the same tools as `net`.

use std::collections::HashMap;

use crate::lanes::{Eight, Lanes};
use crate::model::{Model, kind};
use crate::net::{Look, Mix, Picture, gather};

/// Windows may hang over the picture by this many points.
const EDGE: usize = 2;

enum Work {
    /// Every result from all points in a window.
    Mix {
        mix: Mix,
        size: usize,
        stride: usize,
        back: usize,
    },
    /// Every layer for itself.
    Look(Look),
    /// The whole picture becomes one point.
    Average,
    /// Adds another picture.
    Add(usize),
    /// Multiplies every layer with one number of another picture, which is a single point.
    Times(usize),
    /// Twice as wide and high, with smooth steps in between.
    Grow,
}

/// What happens to every number at the end of a step.
#[derive(Clone, Copy)]
enum Then {
    Nothing,
    /// Negative numbers become zero.
    Relu,
    /// Small numbers fade out.
    Swish,
    /// Everything ends up between 0 and 1.
    Logistic,
}

struct Step {
    from: usize,
    to: usize,
    work: Work,
    then: Then,
}

/// A network that is ready to run.
pub(crate) struct Graph {
    steps: Vec<Step>,
    pictures: Vec<Picture>,
    result: usize,
    window: Vec<f32>,
}

/// Gives every tensor a picture. Those that nobody needs any more are used again.
struct Places {
    pictures: Vec<Picture>,
    of: HashMap<usize, usize>,
    free: Vec<usize>,
}

impl Places {
    fn take(&mut self, tensor: usize, shape: &[usize]) -> Option<usize> {
        let new = Picture::new(shape, EDGE)?;
        let same = |place: &usize| {
            let old = &self.pictures[*place];
            (old.wide, old.high, old.layers) == (new.wide, new.high, new.layers)
        };
        let place = if let Some(at) = self.free.iter().position(same) {
            self.free.swap_remove(at)
        } else {
            self.pictures.push(new);
            self.pictures.len() - 1
        };
        self.of.insert(tensor, place);
        Some(place)
    }
}

impl Graph {
    /// Reads a network. Returns nothing if the file contains something that this can't do.
    pub(crate) fn read(file: &[u8]) -> Option<Self> {
        let model = Model::read(file)?;
        let steps: Vec<_> = model
            .steps
            .iter()
            .filter(|step| step.kind != kind::DEQUANTIZE)
            .collect();
        let mut places = Places {
            pictures: Vec::new(),
            of: HashMap::new(),
            free: Vec::new(),
        };
        places.take(model.input, model.shape(model.input))?;

        let mut work = Vec::new();
        let mut result = 0;
        // Steps that an earlier one has done on the way.
        let mut done_before = Vec::new();
        for (at, step) in steps.iter().enumerate() {
            if done_before.contains(&step.to) {
                continue;
            }
            let (mut to, mut shape) = (step.to, model.shape(step.to).to_vec());
            let done = match step.kind {
                kind::CONV => {
                    let size = model.shape(step.from[1])[1];
                    let back = back(&model, step.from[0], step.to, size, step.stride());
                    let (weights, start) =
                        (model.numbers(step.from[1]), model.numbers(step.from[2]));
                    Work::Mix {
                        mix: Mix::new(&weights, &start, None),
                        size,
                        stride: step.stride(),
                        back,
                    }
                }
                kind::DEPTHWISE => {
                    let size = model.shape(step.from[1])[1];
                    let back = back(&model, step.from[0], step.to, size, step.stride());
                    let (weights, start) =
                        (model.numbers(step.from[1]), model.numbers(step.from[2]));
                    Work::Look(Look::new(&weights, &start, size, step.stride(), back))
                }
                kind::AVERAGE => Work::Average,
                kind::ADD => Work::Add(*places.of.get(&step.from[1])?),
                kind::MUL => Work::Times(*places.of.get(&step.from[1])?),
                kind::RESIZE => Work::Grow,
                // Every point becomes four. We leave them side by side, as four layers of one point.
                kind::SPECIAL => {
                    let weights = model.numbers(step.from[1]);
                    let start = model.numbers(step.from[2]);
                    shape = vec![1, shape[1] / 2, shape[2] / 2, 4];
                    Work::Mix {
                        mix: Mix::new(&weights, &[start[0]; 4], None),
                        size: 1,
                        stride: 1,
                        back: 0,
                    }
                }
                // The last step. We do it at the very end, for the whole mask.
                kind::LOGISTIC => break,
                _ => return None,
            };
            // What follows can be done on the way, if nobody needs the numbers before it.
            let mut then = Then::Nothing;
            let mut users = steps.iter().filter(|step| step.from.contains(&to));
            if let (Some(next), None) = (users.next(), users.next())
                && step.kind != kind::SPECIAL
            {
                then = match next.kind {
                    kind::RELU => Then::Relu,
                    kind::HARD_SWISH => Then::Swish,
                    kind::LOGISTIC => Then::Logistic,
                    _ => Then::Nothing,
                };
                if !matches!(then, Then::Nothing) {
                    to = next.to;
                    done_before.push(to);
                }
            }
            let from = *places.of.get(&step.from[0])?;
            let place = places.take(to, &shape)?;
            work.push(Step {
                from,
                to: place,
                work: done,
                then,
            });
            result = place;
            // Only now, because no step may write where it reads.
            for tensor in &step.from {
                let needed = steps[at + 1..]
                    .iter()
                    .any(|step| step.from.contains(tensor));
                if !needed && let Some(place) = places.of.remove(tensor) {
                    places.free.push(place);
                }
            }
        }
        Some(Self {
            steps: work,
            pictures: places.pictures,
            result,
            window: Vec::new(),
        })
    }

    /// The picture that the network looks at.
    pub(crate) fn input(&mut self) -> &mut Picture {
        &mut self.pictures[0]
    }

    #[cfg_attr(target_arch = "wasm32", target_feature(enable = "simd128"))]
    pub(crate) fn run(&mut self) -> &Picture {
        for step in &self.steps {
            let mut to = std::mem::take(&mut self.pictures[step.to]);
            let from = &self.pictures[step.from];
            match &step.work {
                Work::Average => average(from, &mut to),
                Work::Grow => grow(from, &mut to),
                _ => {}
            }
            for y in 0..to.high {
                let line = to.line(y);
                let row = &mut to.data[line];
                match &step.work {
                    Work::Mix { mix, size: 1, .. } => {
                        let from_row = from.data[from.line(y)].as_flattened();
                        mix.run(from_row, from.groups() * 8, None, row);
                    }
                    Work::Mix {
                        mix,
                        size,
                        stride,
                        back,
                    } => {
                        let wide = to.wide;
                        gather(from, *size, *stride, *back, (wide, y), &mut self.window);
                        mix.run(&self.window, mix.count, None, row);
                    }
                    Work::Look(look) => look.run(from, y, row),
                    Work::Add(other) => {
                        let other = &self.pictures[*other];
                        let (a, b) = (&from.data[from.line(y)], &other.data[other.line(y)]);
                        for ((to, a), b) in row.iter_mut().zip(a).zip(b) {
                            Lanes::load(a).plus(Lanes::load(b)).store(to);
                        }
                    }
                    Work::Times(other) => {
                        let other = &self.pictures[*other];
                        let (a, b) = (&from.data[from.line(y)], &other.data[other.line(0)]);
                        for ((to, a), b) in row.iter_mut().zip(a).zip(b.iter().cycle()) {
                            Lanes::load(a).times(Lanes::load(b)).store(to);
                        }
                    }
                    Work::Average | Work::Grow => {}
                }
                finish(step.then, row);
            }
            self.pictures[step.to] = to;
        }
        &self.pictures[self.result]
    }
}

/// How many points before the picture the first window starts.
fn back(model: &Model, from: usize, to: usize, size: usize, stride: usize) -> usize {
    let (long, short) = (model.shape(from)[1], model.shape(to)[1]);
    ((short - 1) * stride + size).saturating_sub(long) / 2
}

#[cfg_attr(target_arch = "wasm32", target_feature(enable = "simd128"))]
fn finish(then: Then, row: &mut [Eight]) {
    match then {
        Then::Nothing => {}
        Then::Relu => {
            for eight in row {
                Lanes::load(eight).within(f32::MAX).store(eight);
            }
        }
        Then::Swish => {
            let (three, sixth) = (Lanes::load(&[3.0; 8]), Lanes::load(&[1.0 / 6.0; 8]));
            for eight in row {
                let x = Lanes::load(eight);
                x.times(x.plus(three).within(6.0).times(sixth)).store(eight);
            }
        }
        Then::Logistic => {
            for number in row.as_flattened_mut() {
                *number = 1.0 / (1.0 + (-*number).exp());
            }
        }
    }
}

/// The average of every layer.
#[cfg_attr(target_arch = "wasm32", target_feature(enable = "simd128"))]
fn average(from: &Picture, to: &mut Picture) {
    let points = u16::try_from(from.wide * from.high).unwrap_or(u16::MAX);
    let share = Lanes::load(&[1.0 / f32::from(points); 8]);
    let place = to.line(0);
    for (at, to) in to.data[place].iter_mut().enumerate() {
        let mut sum = Lanes::load(&[0.0; 8]);
        for y in 0..from.high {
            for point in from.data[from.line(y)].chunks_exact(from.groups()) {
                sum = sum.plus(Lanes::load(&point[at]));
            }
        }
        sum.times(share).store(to);
    }
}

/// Every point becomes four. Each of them is three quarters of the nearest old point, along both
/// sides, and one quarter of the next one.
#[cfg_attr(target_arch = "wasm32", target_feature(enable = "simd128"))]
fn grow(from: &Picture, to: &mut Picture) {
    let groups = from.groups();
    // The next point is before a first half and behind a second one.
    let pair = |at: usize, count: usize| {
        let near = at / 2;
        let next = if at.is_multiple_of(2) {
            near.saturating_sub(1)
        } else {
            (near + 1).min(count - 1)
        };
        (near, next)
    };
    for y in 0..to.high {
        let (near, next) = pair(y, from.high);
        let (near, next) = (&from.data[from.line(near)], &from.data[from.line(next)]);
        let line = to.line(y);
        for (x, to) in to.data[line].chunks_exact_mut(groups).enumerate() {
            let (left, right) = pair(x, from.wide);
            for (at, to) in to.iter_mut().enumerate() {
                let (a, b) = (left * groups + at, right * groups + at);
                Lanes::load(&[0.0; 8])
                    .plus_times(Lanes::load(&near[a]), 0.562_5)
                    .plus_times(Lanes::load(&near[b]), 0.187_5)
                    .plus_times(Lanes::load(&next[a]), 0.187_5)
                    .plus_times(Lanes::load(&next[b]), 0.062_5)
                    .store(to);
            }
        }
    }
}
