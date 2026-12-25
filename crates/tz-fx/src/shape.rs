// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Soft shapes. A shape is a function that says how far a point is from its surface, with negative
//! numbers inside.

use crate::math::{V3, v};

pub(crate) type Shape = Box<dyn Fn(V3) -> f32>;

/// A ball that may be longer in some directions.
pub(crate) fn egg(middle: V3, radii: V3) -> Shape {
    let least = radii.x.min(radii.y).min(radii.z);
    Box::new(move |p| {
        let p = p - middle;
        (v(p.x / radii.x, p.y / radii.y, p.z / radii.z).length() - 1.0) * least
    })
}

/// A round stick from `a` to `b`, which may get thicker or thinner on the way: all balls between
/// the two at its ends.
pub(crate) fn stick(a: V3, b: V3, thick_a: f32, thick_b: f32) -> Shape {
    let (way, long) = ((b - a).unit(), (b - a).length().max(1e-6));
    let growth = ((thick_b - thick_a) / long).clamp(-0.99, 0.99);
    let lean = growth / (1.0 - growth * growth).sqrt();
    Box::new(move |p| {
        let (along, square) = ((p - a).dot(way), (p - a).dot(p - a));
        let away = (square - along * along).max(0.0).sqrt();
        // The nearest ball is not the one straight below, but a little towards the thick end.
        let ball = (along + lean * away).clamp(0.0, long);
        (along - ball).hypot(away) - (thick_a + growth * ball)
    })
}

/// A bent stick through several points.
pub(crate) fn wire(points: &[V3], thick: f32) -> Shape {
    union(
        points
            .windows(2)
            .map(|ends| stick(ends[0], ends[1], thick, thick))
            .collect(),
    )
}

/// Points on a circle around `middle`, from one angle to another, seen from the front.
pub(crate) fn arc(middle: V3, radius: f32, from: f32, to: f32) -> Vec<V3> {
    const STEPS: u8 = 10;
    let point = |step| {
        let angle = from + (to - from) * f32::from(step) / f32::from(STEPS);
        let (s, c) = angle.to_radians().sin_cos();
        middle + v(c * radius, s * radius, 0.0)
    };
    (0..=STEPS).map(point).collect()
}

/// All shapes together, with sharp seams.
pub(crate) fn union(shapes: Vec<Shape>) -> Shape {
    Box::new(move |p| {
        shapes
            .iter()
            .fold(f32::MAX, |least, shape| least.min(shape(p)))
    })
}

/// Two shapes that melt into each other over a distance of `soft`.
pub(crate) fn melt(a: Shape, b: Shape, soft: f32) -> Shape {
    Box::new(move |p| {
        let (a, b) = (a(p), b(p));
        let near = (soft - (a - b).abs()).max(0.0) / soft;
        a.min(b) - near * near * soft * 0.25
    })
}

/// The first shape without the second.
pub(crate) fn cut(a: Shape, b: Shape) -> Shape {
    Box::new(move |p| a(p).max(-b(p)))
}

/// A flat figure with this outline, cut out of dough of this thickness, with round edges.
pub(crate) fn cookie(outline: &[[f32; 2]], thick: f32, round: f32) -> Shape {
    let flat = Drawing::new(outline);
    Box::new(move |p| {
        let (across, deep) = (flat.at(p.x, p.y), p.z.abs() - thick * 0.5 + round);
        across.max(0.0).hypot(deep.max(0.0)) + across.max(deep).min(0.0) - round
    })
}

/// How far each point of the plane is from an outline, with negative numbers inside. Kept for a grid
/// of points, because measuring takes long and is needed often.
struct Drawing {
    corner: [f32; 2],
    step: f32,
    /// How many points a row has.
    row: usize,
    far: Vec<f32>,
}

impl Drawing {
    const FINE: u8 = 96;

    fn new(outline: &[[f32; 2]]) -> Self {
        let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
        for (axis, value) in outline
            .iter()
            .flat_map(|point| point.iter().copied().enumerate())
        {
            low[axis] = low[axis].min(value);
            high[axis] = high[axis].max(value);
        }
        let size = (high[0] - low[0]).max(high[1] - low[1]) * 1.2;
        let corner = [0, 1].map(|axis| (low[axis] + high[axis] - size) * 0.5);
        let step = size / f32::from(Self::FINE);
        let along = move |n: u8, axis: usize| corner[axis] + f32::from(n) * step;
        let points = (0..=Self::FINE).flat_map(|y| (0..=Self::FINE).map(move |x| (x, y)));
        Self {
            corner,
            step,
            row: usize::from(Self::FINE) + 1,
            far: points
                .map(|(x, y)| measure(outline, along(x, 0), along(y, 1)))
                .collect(),
        }
    }

    fn at(&self, x: f32, y: f32) -> f32 {
        let last = f32::from(Self::FINE) - 0.001;
        let place = [
            (x - self.corner[0]) / self.step,
            (y - self.corner[1]) / self.step,
        ];
        let near = place.map(|n| n.clamp(0.0, last));
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "just clamped"
        )]
        let [i, j] = near.map(|n| n as usize);
        let [s, t] = near.map(f32::fract);
        let at = |i: usize, j: usize| self.far[j * self.row + i];
        let (below, above) = (
            at(i, j) + (at(i + 1, j) - at(i, j)) * s,
            at(i, j + 1) + (at(i + 1, j + 1) - at(i, j + 1)) * s,
        );
        // Outside of the grid, at least as far as the grid is.
        let beyond = (place[0] - near[0]).hypot(place[1] - near[1]) * self.step;
        below + (above - below) * t + beyond
    }
}

/// How far a point is from the nearest side of an outline.
fn measure(outline: &[[f32; 2]], x: f32, y: f32) -> f32 {
    let (mut nearest, mut inside) = (f32::MAX, false);
    for (at, [bx, by]) in outline.iter().enumerate() {
        let [ax, ay] = outline[(at + outline.len() - 1) % outline.len()];
        let (sx, sy, px, py) = (bx - ax, by - ay, x - ax, y - ay);
        let along = ((px * sx + py * sy) / (sx * sx + sy * sy)).clamp(0.0, 1.0);
        nearest = nearest.min((px - along * sx).hypot(py - along * sy));
        if (ay > y) != (*by > y) && px < py / sy * sx {
            inside = !inside;
        }
    }
    if inside { -nearest } else { nearest }
}

/// A round pot: `half` as high above and below its middle, with these two radii and round edges.
/// With `wider`, it gets wider towards the top, by that much per unit of height.
pub(crate) fn pot(middle: V3, [wide, deep]: [f32; 2], half: f32, round: f32, wider: f32) -> Shape {
    Box::new(move |p| {
        let p = p - middle;
        let grow = 1.0 + wider * p.y / wide;
        let away = (p.x / (wide * grow)).hypot(p.z / (deep * grow));
        let across = (away - 1.0) * wide.min(deep) * grow + round;
        let high = p.y.abs() - half + round;
        // A little less than the distance, because the sides may lean.
        (across.max(0.0).hypot(high.max(0.0)) + across.max(high).min(0.0) - round) * 0.95
    })
}

/// The same shape somewhere else, and larger or smaller.
pub(crate) fn moved(shape: Shape, to: V3, size: f32) -> Shape {
    Box::new(move |p| shape((p - to) * (1.0 / size)) * size)
}

/// Everything above the height `y`.
pub(crate) fn above(y: f32) -> Shape {
    Box::new(move |p| y - p.y)
}

/// The same shape, flatter from front to back.
pub(crate) fn flat(shape: Shape, depth: f32) -> Shape {
    Box::new(move |p| shape(v(p.x, p.y, p.z / depth)) * depth)
}
