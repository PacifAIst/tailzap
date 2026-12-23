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
pub(crate) fn cookie(outline: Vec<[f32; 2]>, thick: f32, round: f32) -> Shape {
    Box::new(move |p| {
        // How far the point is from the nearest side of the outline, and whether it is inside.
        let (mut nearest, mut inside) = (f32::MAX, false);
        for (at, [bx, by]) in outline.iter().enumerate() {
            let [ax, ay] = outline[(at + outline.len() - 1) % outline.len()];
            let (sx, sy, px, py) = (bx - ax, by - ay, p.x - ax, p.y - ay);
            let along = ((px * sx + py * sy) / (sx * sx + sy * sy)).clamp(0.0, 1.0);
            nearest = nearest.min((px - along * sx).hypot(py - along * sy));
            if (ay > p.y) != (*by > p.y) && px < py / sy * sx {
                inside = !inside;
            }
        }
        let flat = if inside { -nearest } else { nearest };
        let (across, deep) = (flat, p.z.abs() - thick * 0.5 + round);
        across.max(0.0).hypot(deep.max(0.0)) + across.max(deep).min(0.0) - round
    })
}

/// Everything above the height `y`.
pub(crate) fn above(y: f32) -> Shape {
    Box::new(move |p| y - p.y)
}

/// The same shape, flatter from front to back.
pub(crate) fn flat(shape: Shape, depth: f32) -> Shape {
    Box::new(move |p| shape(v(p.x, p.y, p.z / depth)) * depth)
}
