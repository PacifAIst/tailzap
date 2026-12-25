// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Runs a face network.
//!
//! This is not a general engine. Both face networks repeat one block: look at the neighbours of a
//! point, mix the layers of the point, add what was there before, and shrink negative numbers. So
//! that is done in one go, row by row, and everything it needs stays close to the processor.

use std::collections::HashMap;

use crate::lanes::{Eight, Lanes};
use crate::model::{Model, kind};

const LANES: usize = 8;

/// A picture with many layers. All layers of a point are side by side, filled up with zeros to a
/// multiple of eight. Around the picture is an edge of zeros, so that windows may hang over it.
#[derive(Default)]
pub(crate) struct Picture {
    pub(crate) wide: usize,
    pub(crate) high: usize,
    pub(crate) layers: usize,
    edge: usize,
    pub(crate) data: Vec<Eight>,
}

impl Picture {
    pub(crate) fn new(shape: &[usize], edge: usize) -> Option<Self> {
        let [1, high, wide, layers] = *shape else {
            return None;
        };
        let points = (wide + 2 * edge) * (high + 2 * edge);
        Some(Self {
            wide,
            high,
            layers,
            edge,
            data: vec![[0.0; LANES]; points * layers.div_ceil(LANES)],
        })
    }

    /// How many groups of eight layers a point has.
    pub(crate) fn groups(&self) -> usize {
        self.layers.div_ceil(LANES)
    }

    /// The distance from one row to the next.
    pub(crate) fn row(&self) -> usize {
        (self.wide + 2 * self.edge) * self.groups()
    }

    pub(crate) fn at(&self, x: usize, y: usize) -> usize {
        (y + self.edge) * self.row() + (x + self.edge) * self.groups()
    }

    /// Where the row `y` is, without the edge.
    pub(crate) fn line(&self, y: usize) -> std::ops::Range<usize> {
        let start = self.at(0, y);
        start..start + self.wide * self.groups()
    }

    /// All layers of one point.
    pub(crate) fn point(&self, x: usize, y: usize) -> &[f32] {
        let start = self.at(x, y);
        &self.data[start..start + self.groups()].as_flattened()[..self.layers]
    }

    pub(crate) fn point_mut(&mut self, x: usize, y: usize) -> &mut [f32] {
        let (start, layers) = (self.at(x, y), self.layers);
        let end = start + self.groups();
        &mut self.data[start..end].as_flattened_mut()[..layers]
    }
}

/// Turns the numbers of one point into others: every result is a sum of all numbers, each times its
/// own weight.
pub(crate) struct Mix {
    /// How many numbers go in.
    pub(crate) count: usize,
    /// For every eight results, one after the other: the weights of the first number, the second...
    weights: Vec<Eight>,
    start: Vec<Eight>,
    /// What negative results are multiplied with.
    slope: Option<Vec<Eight>>,
}

impl Mix {
    /// `weights` has all weights of the first result, then all of the second.
    pub(crate) fn new(weights: &[f32], start: &[f32], slope: Option<&[f32]>) -> Self {
        let results = start.len();
        let count = weights.len() / results;
        let mut packed = vec![[0.0; LANES]; count * results.div_ceil(LANES)];
        for (result, weights) in weights.chunks_exact(count).enumerate() {
            for (at, weight) in weights.iter().enumerate() {
                packed[result / LANES * count + at][result % LANES] = *weight;
            }
        }
        Self {
            count,
            weights: packed,
            start: eights(start),
            slope: slope.map(eights),
        }
    }

    /// Handles a row. Each point takes `stride` numbers of `from`. `before` is added to the results,
    /// and may have fewer groups per point.
    #[cfg_attr(target_arch = "wasm32", target_feature(enable = "simd128"))]
    pub(crate) fn run(
        &self,
        from: &[f32],
        stride: usize,
        before: Option<(&[Eight], usize)>,
        to: &mut [Eight],
    ) {
        let groups = self.start.len();
        let wide = to.len() / groups;
        for (at, start) in self.start.iter().enumerate() {
            let group = Group {
                weights: &self.weights[at * self.count..(at + 1) * self.count],
                start,
                slope: self.slope.as_ref().map(|slope| &slope[at]),
                before: before.filter(|(_, groups)| at < *groups),
                at,
                groups,
            };
            // Several points together, so that each weight is only loaded once for all of them.
            let mut x = 0;
            while x < wide {
                x += match wide - x {
                    4.. => group.run::<4>(from, stride, x, to),
                    2..4 => group.run::<2>(from, stride, x, to),
                    _ => group.run::<1>(from, stride, x, to),
                };
            }
        }
    }
}

/// What it takes to make eight results of a point.
struct Group<'a> {
    weights: &'a [Eight],
    start: &'a Eight,
    slope: Option<&'a Eight>,
    before: Option<(&'a [Eight], usize)>,
    /// Which eight results of how many groups.
    at: usize,
    groups: usize,
}

impl Group<'_> {
    /// Handles `N` points, starting with number `x`. Returns `N`.
    #[inline]
    #[cfg_attr(target_arch = "wasm32", target_feature(enable = "simd128"))]
    fn run<const N: usize>(
        &self,
        from: &[f32],
        stride: usize,
        x: usize,
        to: &mut [Eight],
    ) -> usize {
        let points: [&[f32]; N] =
            std::array::from_fn(|n| &from[(x + n) * stride..][..self.weights.len()]);
        let mut sums = [Lanes::load(self.start); N];
        for (at, weights) in self.weights.iter().enumerate() {
            let weights = Lanes::load(weights);
            for (sum, point) in sums.iter_mut().zip(points) {
                *sum = sum.plus_times(weights, point[at]);
            }
        }
        for (n, mut sum) in sums.into_iter().enumerate() {
            if let Some((before, groups)) = self.before {
                sum = sum.plus(Lanes::load(&before[(x + n) * groups + self.at]));
            }
            if let Some(slope) = self.slope {
                sum = sum.shrink(Lanes::load(slope));
            }
            sum.store(&mut to[(x + n) * self.groups + self.at]);
        }
        N
    }
}

fn eights(numbers: &[f32]) -> Vec<Eight> {
    let fill = |some: &[f32]| std::array::from_fn(|at| some.get(at).copied().unwrap_or_default());
    numbers.chunks(LANES).map(fill).collect()
}

/// A window that looks at every layer for itself.
pub(crate) struct Look {
    /// How many points it has along each side.
    size: usize,
    /// For every eight layers, the weights of all its points.
    weights: Vec<Eight>,
    start: Vec<Eight>,
    stride: usize,
    /// How many points before the picture the first window starts.
    back: usize,
}

impl Look {
    pub(crate) fn new(
        weights: &[f32],
        start: &[f32],
        size: usize,
        stride: usize,
        back: usize,
    ) -> Self {
        let layers = start.len();
        let weight = |group: usize, point: usize, lane: usize| {
            let layer = group * LANES + lane;
            if layer < layers {
                weights[point * layers + layer]
            } else {
                0.0
            }
        };
        let groups = 0..layers.div_ceil(LANES);
        Self {
            size,
            weights: groups
                .flat_map(|group| (0..size * size).map(move |point| (group, point)))
                .map(|(group, point)| std::array::from_fn(|lane| weight(group, point, lane)))
                .collect(),
            start: eights(start),
            stride,
            back,
        }
    }

    /// Makes the row `y` of the result.
    pub(crate) fn run(&self, from: &Picture, y: usize, to: &mut [Eight]) {
        match self.size {
            3 => self.slide::<3>(from, y, to),
            _ => self.slide::<5>(from, y, to),
        }
    }

    #[cfg_attr(target_arch = "wasm32", target_feature(enable = "simd128"))]
    fn slide<const SIZE: usize>(&self, from: &Picture, y: usize, to: &mut [Eight]) {
        let groups = self.start.len();
        let first = from.at(0, y * self.stride) - self.back * (from.row() + groups);
        let every: [usize; SIZE] = std::array::from_fn(|row| row);
        for (x, to) in to.chunks_exact_mut(groups).enumerate() {
            let left = first + x * self.stride * groups;
            let rows = every.map(|row| &from.data[left + row * from.row()..][..SIZE * groups]);
            let weights = self.weights.chunks_exact(SIZE * SIZE);
            for ((at, to), weights) in to.iter_mut().enumerate().zip(weights) {
                let mut sum = Lanes::load(&self.start[at]);
                for (row, weights) in rows.iter().zip(weights.as_chunks::<SIZE>().0) {
                    for (column, weights) in weights.iter().enumerate() {
                        let numbers = Lanes::load(&row[column * groups + at]);
                        sum = sum.plus_product(numbers, Lanes::load(weights));
                    }
                }
                sum.store(to);
            }
        }
    }
}

enum Work {
    /// Every result from all points in a window of `size` by `size`. The first window starts `back`
    /// points before the picture.
    Window {
        size: usize,
        stride: usize,
        back: usize,
    },
    /// The block that both networks repeat. With `again`, the input is added to the result.
    Block { look: Look, again: bool },
}

struct Step {
    from: usize,
    to: usize,
    work: Work,
    mix: Mix,
}

/// A network that is ready to run.
pub(crate) struct Net {
    steps: Vec<Step>,
    pictures: Vec<Picture>,
    /// The pictures that no other step needs, in the order of the file.
    results: Vec<usize>,
    /// Rows that are only needed for a moment.
    row: Vec<Eight>,
    pooled: Vec<Eight>,
    window: Vec<f32>,
}

impl Net {
    /// Reads a network. Returns nothing if the file contains something that this can't do.
    pub(crate) fn read(file: &[u8]) -> Option<Self> {
        let model = Model::read(file)?;
        let mut pictures = vec![Picture::new(model.shape(model.input), 2)?];
        let mut places = HashMap::from([(model.input, 0)]);
        let mut steps = Vec::new();
        for conv in model.steps.iter().filter(|step| step.kind == kind::CONV) {
            let next = |tensor: usize, kinds: &[i32]| {
                model
                    .steps
                    .iter()
                    .find(|step| step.from.contains(&tensor) && kinds.contains(&step.kind))
            };
            let mut to = conv.to;
            let mut again = None;
            if let Some(add) = next(to, &[kind::ADD]) {
                again = add.from.iter().copied().find(|tensor| *tensor != to);
                to = add.to;
            }
            let start = model.numbers(conv.from[2]);
            let mut slope = None;
            if let Some(step) = next(to, &[kind::PRELU, kind::RELU]) {
                slope = Some(match step.kind {
                    kind::PRELU => model.numbers(step.from[1]),
                    _ => vec![0.0; start.len()],
                });
                to = step.to;
            }
            let mix = Mix::new(&model.numbers(conv.from[1]), &start, slope.as_deref());

            let look = model
                .source(conv.from[0])
                .filter(|step| step.kind == kind::DEPTHWISE);
            let (from, work) = if let Some(look) = look {
                // On its way, the input may be made smaller and get more, empty layers.
                while let Some(step) = again.and_then(|tensor| model.source(tensor))
                    && [kind::PAD, kind::MAX_POOL].contains(&step.kind)
                {
                    again = Some(step.from[0]);
                }
                if again.is_some_and(|tensor| tensor != look.from[0]) {
                    return None;
                }
                let (weights, start) = (model.numbers(look.from[1]), model.numbers(look.from[2]));
                // A window that moves by two points hangs over the edge only at the right and the
                // bottom.
                let back = usize::from(look.stride() == 1);
                let look_at = Look::new(&weights, &start, 3, look.stride(), back);
                (
                    look.from[0],
                    Work::Block {
                        look: look_at,
                        again: again.is_some(),
                    },
                )
            } else {
                let (size, stride) = (model.shape(conv.from[1])[1], conv.stride());
                let (long, short) = (model.shape(conv.from[0])[1], model.shape(conv.to)[1]);
                let over = ((short - 1) * stride + size).saturating_sub(long);
                let back = if conv.hangs_over() { over / 2 } else { 0 };
                (conv.from[0], Work::Window { size, stride, back })
            };
            pictures.push(Picture::new(model.shape(to), 1)?);
            places.insert(to, pictures.len() - 1);
            steps.push(Step {
                from: *places.get(&from)?,
                to: pictures.len() - 1,
                work,
                mix,
            });
        }
        let used = |place: usize| steps.iter().any(|step| step.from == place);
        Some(Self {
            results: (1..pictures.len()).filter(|place| !used(*place)).collect(),
            steps,
            pictures,
            row: Vec::new(),
            pooled: Vec::new(),
            window: Vec::new(),
        })
    }

    /// Shows the network a picture, given as red, green, blue and one unused byte for each point.
    /// Black becomes `black`, and white is `range` more than that.
    pub(crate) fn see(&mut self, rgba: &[u8], range: f32, black: f32) {
        let picture = &mut self.pictures[0];
        for (y, row) in rgba
            .chunks_exact(4 * picture.wide)
            .take(picture.high)
            .enumerate()
        {
            for (x, colors) in row.chunks_exact(4).enumerate() {
                for (to, color) in picture.point_mut(x, y).iter_mut().zip(colors) {
                    *to = f32::from(*color) / 255.0 * range + black;
                }
            }
        }
    }

    pub(crate) fn result(&self, number: usize) -> &Picture {
        &self.pictures[self.results[number]]
    }

    #[cfg_attr(target_arch = "wasm32", target_feature(enable = "simd128"))]
    pub(crate) fn run(&mut self) {
        for step in &self.steps {
            // Every step writes to a picture behind the one that it reads.
            let (before, after) = self.pictures.split_at_mut(step.to);
            let (from, to) = (&before[step.from], &mut after[0]);
            for y in 0..to.high {
                let start = to.at(0, y);
                let end = start + to.wide * to.groups();
                let wide = to.wide;
                let result = &mut to.data[start..end];
                match &step.work {
                    Work::Window { size: 1, .. } => {
                        let start = from.at(0, y);
                        let row = &from.data[start..start + wide * from.groups()];
                        step.mix
                            .run(row.as_flattened(), from.groups() * LANES, None, result);
                    }
                    Work::Window { size, stride, back } => {
                        gather(from, *size, *stride, *back, (wide, y), &mut self.window);
                        step.mix.run(&self.window, step.mix.count, None, result);
                    }
                    Work::Block { look, again } => {
                        let groups = from.groups();
                        self.row.resize(wide * groups, [0.0; LANES]);
                        look.run(from, y, &mut self.row);
                        let before = if !again {
                            None
                        } else if look.stride == 1 {
                            let start = from.at(0, y);
                            Some((&from.data[start..start + wide * groups], groups))
                        } else {
                            self.pooled.resize(wide * groups, [0.0; LANES]);
                            pool(from, y, &mut self.pooled);
                            Some((&self.pooled[..], groups))
                        };
                        let row = self.row.as_flattened();
                        step.mix.run(row, groups * LANES, before, result);
                    }
                }
            }
        }
    }
}

/// Puts all numbers of every window in a row one after the other.
pub(crate) fn gather(
    from: &Picture,
    size: usize,
    stride: usize,
    back: usize,
    (wide, y): (usize, usize),
    to: &mut Vec<f32>,
) {
    to.clear();
    let first = from.at(0, y * stride) - back * (from.row() + from.groups());
    for x in 0..wide {
        for row in 0..size {
            for column in 0..size {
                let at = first + row * from.row() + (x * stride + column) * from.groups();
                let point = from.data[at..at + from.groups()].as_flattened();
                to.extend_from_slice(&point[..from.layers]);
            }
        }
    }
}

/// Makes one point of every four: the largest number of each layer.
#[cfg_attr(target_arch = "wasm32", target_feature(enable = "simd128"))]
fn pool(from: &Picture, y: usize, to: &mut [Eight]) {
    let groups = from.groups();
    let start = from.at(0, 2 * y);
    let (above, below) = (&from.data[start..], &from.data[start + from.row()..]);
    for (x, to) in to.chunks_exact_mut(groups).enumerate() {
        for (at, to) in to.iter_mut().enumerate() {
            let (left, right) = (2 * x * groups + at, (2 * x + 1) * groups + at);
            let two = |row: &[Eight]| Lanes::load(&row[left]).largest(Lanes::load(&row[right]));
            two(above).largest(two(below)).store(to);
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::{DETECT, LANDMARK};

    /// The same picture as in `vectors/face.py`.
    fn pattern(side: usize) -> Vec<u8> {
        let points = (0..side * side).map(|at| (at % side, at / side));
        points
            .flat_map(|(x, y)| {
                [0, 1, 2, 3].map(|color| {
                    let value = x * 3 + y * 5 + color * 60 + (x * y) % 97;
                    value.to_le_bytes()[0]
                })
            })
            .collect()
    }

    fn all(picture: &Picture) -> Vec<f32> {
        let points = (0..picture.high).flat_map(|y| (0..picture.wide).map(move |x| (x, y)));
        points
            .flat_map(|(x, y)| picture.point(x, y))
            .copied()
            .collect()
    }

    fn assert_same(ours: &[f32], theirs: &Value) {
        let theirs = theirs.as_array().unwrap();
        assert_eq!(ours.len(), theirs.len());
        for (at, (our, their)) in ours.iter().zip(theirs).enumerate() {
            let their = their.as_f64().unwrap();
            assert!(
                (f64::from(*our) - their).abs() < 0.001,
                "{our} is not {their}, at {at}"
            );
        }
    }

    #[test]
    fn both_networks_answer_like_googles_own_engine() {
        let vectors = include_str!("../../../vectors/face.json");
        let vectors: Value = serde_json::from_str(vectors).unwrap();

        let mut net = Net::read(DETECT).unwrap();
        net.see(&pattern(128), 2.0, -1.0);
        net.run();
        let sure = [all(net.result(0)), all(net.result(1))].concat();
        assert_same(&sure, &vectors["detect"]["sure"]);
        let boxes = [all(net.result(2)), all(net.result(3))].concat();
        for (guess, theirs) in vectors["detect"]["boxes"].as_object().unwrap() {
            let at = guess.parse::<usize>().unwrap() * 16;
            assert_same(&boxes[at..at + 16], theirs);
        }

        let mut net = Net::read(LANDMARK).unwrap();
        net.see(&pattern(192), 1.0, 0.0);
        net.run();
        assert_same(&all(net.result(0)), &vectors["landmark"]["present"]);
        assert_same(&all(net.result(1)), &vectors["landmark"]["points"]);
    }
}
