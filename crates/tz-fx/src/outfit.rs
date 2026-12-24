//! Things to wear. All lengths are in centimetres on the average head: its middle is 0, the eyes are
//! at a height of 2.6, the forehead ends at 8.3, the chin at -9.4, and the tip of the nose is 7.5 in
//! front.

use crate::figure::{Finish, Part, linear, part};
use crate::math::{V3, v};
use crate::mesh::{Mesh, tube};
use crate::shape::{Shape, cookie, cut, egg, flat, melt, moved, pot, stick, union};

const FUR: u32 = 0xff_8a_1f;
const PINK: u32 = 0xff_a7_a0;
const GOLD: u32 = 0xff_b9_1f;
const RED: u32 = 0xe3_12_2d;
const BLUE: u32 = 0x2b_3c_ff;
const ZAP: u32 = 0xff_e0_3d;
const DARK: u32 = 0x2a_15_0a;

impl Part {
    fn with(self, finish: Finish) -> Self {
        Self { finish, ..self }
    }

    /// The same for the other side of the face.
    fn mirrored(&self) -> Self {
        Self {
            mesh: self.mesh.mirrored(),
            ..*self
        }
    }
}

/// A bent wire through some points, which may get thinner on the way. The curve is round, also where
/// the points make a corner (Catmull and Rom, 1974).
pub(crate) fn curve(points: &[(V3, f32)]) -> Vec<(V3, f32)> {
    const STEPS: u8 = 8;
    let at = |n: usize| points[n.min(points.len() - 1)];
    let mut path = vec![points[0]];
    for n in 0..points.len() - 1 {
        let (a, b, c, d) = (at(n.saturating_sub(1)), at(n), at(n + 1), at(n + 2));
        for step in 1..=STEPS {
            let s = f32::from(step) / f32::from(STEPS);
            let bend = (a.0 * -1.0 + b.0 * 3.0 - c.0 * 3.0 + d.0) * (s * s * s)
                + (a.0 * 2.0 - b.0 * 5.0 + c.0 * 4.0 - d.0) * (s * s)
                + (c.0 - a.0) * s
                + b.0 * 2.0;
            path.push((bend * 0.5, b.1 + (c.1 - b.1) * s));
        }
    }
    path
}

fn wire(color: u32, path: &[(V3, f32)], front: V3) -> Part {
    let [mesh, _] = tube(path, front, 16, |_| false);
    Part {
        color: linear(color),
        finish: Finish::Clay,
        mesh,
    }
}

/// Something round, as if made on a potter's wheel: heights and radii from the bottom to the top. A
/// head is longer than wide, and so is this.
fn turned(color: u32, outline: &[(f32, f32)], bend: impl Fn(f32) -> f32) -> Part {
    const LONGER: f32 = 1.12;
    const MIDDLE: f32 = -3.2;
    let path: Vec<(V3, f32)> = outline
        .iter()
        .map(|(y, radius)| (v(0., *y, 0.), *radius))
        .collect();
    let [mut mesh, _] = tube(&path, FRONT, 44, |_| false);
    for corner in mesh.corners.as_chunks_mut::<6>().0 {
        let [x, y, z, up_x, up_y, up_z] = corner;
        let slope = (bend(*x + 0.01) - bend(*x - 0.01)) / 0.02;
        (*y, *z) = (*y + bend(*x), *z * LONGER + MIDDLE);
        let up = v(*up_x - slope * *up_y, *up_y, *up_z / LONGER).unit();
        (*up_x, *up_y, *up_z) = (up.x, up.y, up.z);
    }
    Part {
        color: linear(color),
        finish: Finish::Clay,
        mesh,
    }
}

/// The same on both sides of the face.
fn both(side: impl Fn(f32) -> Part) -> [Part; 2] {
    [side(-1.0), side(1.0)]
}

const FRONT: V3 = v(0., 0., 1.);
const UP: V3 = v(0., 1., 0.);

/// A top hat with a band and our bolt on it.
pub(crate) fn hat() -> Vec<Part> {
    // The brim bends up at the sides, outside of the crown.
    let bend = |x: f32| 0.09 * (x.abs() - 7.4).max(0.0).powf(1.5);
    let brim = [
        (7.48, 5.5),
        (7.49, 9.0),
        (7.5, 11.5),
        (7.58, 11.95),
        (7.74, 12.17),
        (7.9, 12.24),
        (8.06, 12.17),
        (8.22, 11.95),
        (8.3, 11.5),
        (8.31, 9.0),
        (8.32, 7.0),
    ];
    let crown = [
        (8.0, 7.72),
        (10.0, 7.76),
        (13.0, 7.86),
        (16.0, 8.0),
        (19.4, 8.22),
        (19.8, 8.2),
        (20.1, 8.06),
        (20.3, 7.78),
        (20.36, 7.4),
        (20.37, 6.8),
        (20.38, 3.0),
        (20.39, 0.01),
    ];
    let ribbon = [
        (8.5, 7.7),
        (8.52, 7.95),
        (8.62, 8.05),
        (9.8, 8.1),
        (10.95, 8.14),
        (11.05, 8.04),
        (11.07, 7.7),
    ];
    let bolt = moved(crate::figure::bolt(), v(0., 10.0, 5.95), 1.75);
    vec![
        turned(BLUE, &brim, bend),
        turned(BLUE, &crown, |_| 0.0),
        turned(ZAP, &ribbon, |_| 0.0),
        part(BLUE, &bolt, v(0., 10.0, 5.95), 2.2, 30),
    ]
}

/// Soft golden spikes with balls on top, and stones around the band.
pub(crate) fn crown() -> Vec<Part> {
    const SPIKES: u8 = 9;
    let around = |n: f32, far: f32, y: f32| {
        // The first one is in the middle of the front.
        let (s, c) = (n / f32::from(SPIKES) * std::f32::consts::TAU).sin_cos();
        v(s * 7.6 * far, y, c * 8.5 * far - 3.2)
    };
    let all = || (0..SPIKES).map(f32::from);
    let spikes = all().map(|n| stick(around(n, 1.0, 9.4), around(n, 1.1, 14.0), 1.55, 0.3));
    // Hollow, so that the spikes are thin.
    let spikes = cut(
        union(spikes.collect()),
        pot(v(0., 12.0, -3.2), [7.15, 8.05], 9.0, 0.0, -0.045),
    );
    let band = cut(
        pot(v(0., 9.4, -3.2), [8.4, 9.3], 1.5, 0.5, 0.0),
        pot(v(0., 9.4, -3.2), [7.2, 8.1], 9.0, 0.0, 0.0),
    );
    let tops = all().map(|n| around(n, 1.115, 14.7));
    let stones = |first: usize| {
        all()
            .skip(first)
            .step_by(2)
            .map(|n| around(n + 0.5, 1.09, 9.5))
    };
    let middle = v(0., 11.6, -3.2);
    vec![
        part(GOLD, &melt(band, spikes, 0.5), middle, 10.9, 60).with(Finish::Metal),
        balls(GOLD, tops, 0.82).with(Finish::Metal),
        balls(RED, stones(0), 0.8),
        balls(BLUE, stones(1), 0.8),
    ]
}

/// Many balls of the same size.
fn balls(color: u32, middles: impl Iterator<Item = V3>, radius: f32) -> Part {
    const STEPS: u8 = 8;
    let mut all = Mesh::default();
    for middle in middles {
        let path: Vec<(V3, f32)> = (0..=STEPS)
            .map(|n| {
                let (s, c) = (f32::from(n) / f32::from(STEPS) * std::f32::consts::PI).sin_cos();
                (middle - v(0., c * radius, 0.), (s * radius).max(0.001))
            })
            .collect();
        let [ball, _] = tube(&path, FRONT, 12, |_| false);
        all.join(&ball);
    }
    Part {
        color: linear(color),
        finish: Finish::Clay,
        mesh: all,
    }
}

/// Our cat's ears.
pub(crate) fn ears() -> Vec<Part> {
    let ear = |side: f32, thick: f32, front: f32, high: f32| -> Shape {
        let cone = stick(
            v(side * 4.7, 10.3, 0.),
            v(side * 7.0, high, 0.),
            thick,
            0.35,
        );
        moved(flat(cone, 0.42), v(0., 0., front), 1.0)
    };
    let pair = |thick, front, high| {
        union(vec![
            ear(-1.0, thick, front, high),
            ear(1.0, thick, front, high),
        ])
    };
    vec![
        part(FUR, &pair(3.0, -1.2, 17.2), v(0., 12.6, -1.2), 9.0, 54),
        part(PINK, &pair(1.9, -0.45, 15.6), v(0., 12.4, -0.6), 8.0, 50),
    ]
}

pub(crate) fn horns() -> Vec<Part> {
    let horn = |side: f32| {
        let path = [
            (v(side * 3.9, 8.4, 1.6), 1.45),
            (v(side * 5.3, 10.7, 2.2), 1.25),
            (v(side * 6.2, 13.0, 2.0), 0.85),
            (v(side * 5.9, 15.2, 1.4), 0.42),
            (v(side * 5.1, 16.8, 0.9), 0.05),
        ];
        wire(RED, &curve(&path), FRONT)
    };
    both(horn).into()
}

/// A ring of light above the head, and its shine.
pub(crate) fn halo() -> Vec<Part> {
    const STEPS: u8 = 56;
    let ring = |thick: f32| -> Vec<(V3, f32)> {
        (0..=STEPS)
            .map(|n| {
                let (s, c) = (f32::from(n) / f32::from(STEPS) * std::f32::consts::TAU).sin_cos();
                (v(s * 6.6, 16.4 + c * 1.6, c * 6.0 - 2.5), thick)
            })
            .collect()
    };
    vec![
        wire(ZAP, &ring(0.62), UP).with(Finish::Light),
        wire(ZAP, &ring(2.1), UP).with(Finish::Shine),
    ]
}

/// The outline of one lens, around its middle.
fn lens(wide: f32, high: f32) -> Vec<[f32; 2]> {
    let bend = |n: f32| n.signum() * n.abs().powf(0.62);
    (0..48_u8)
        .map(|n| {
            let (s, c) = (f32::from(n) / 48.0 * std::f32::consts::TAU).sin_cos();
            let (x, y) = (bend(c), bend(s));
            // Wider at the top, and higher at the outer corner.
            [x * wide * (1.0 + 0.09 * y), y * high + 0.22 * x]
        })
        .collect()
}

fn heart(size: f32) -> Vec<[f32; 2]> {
    (0..56_u8)
        .map(|n| {
            let t = f32::from(n) / 56.0 * std::f32::consts::TAU;
            let y =
                13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
            [t.sin().powi(3) * size, (y + 2.5) / 16.0 * size]
        })
        .collect()
}

/// Two lenses, a frame around them, a bridge over the nose, and two arms that go behind the ears.
fn glasses(frame: u32, glass: u32, outline: impl Fn(f32) -> Vec<[f32; 2]>, hinge: V3) -> Vec<Part> {
    /// The middle of the lens on the right side of the picture.
    const AT: V3 = v(3.3, 2.35, 5.7);
    // The frame is a ring of wire, a little thicker at the top.
    let mut ring: Vec<(V3, f32)> = outline(0.92)
        .iter()
        .map(|[x, y]| (AT + v(*x, *y, 0.), 0.4 + 0.035 * y))
        .collect();
    ring.push(ring[0]);
    let pane = cookie(&outline(0.92), 0.3, 0.1);
    let arm = [
        (v(hinge.x, hinge.y, hinge.z), 0.42),
        (v(6.95, hinge.y - 0.1, 2.6), 0.36),
        (v(7.65, 3.2, -1.8), 0.34),
        (v(7.75, 2.7, -4.2), 0.34),
        (v(7.4, 0.6, -6.2), 0.3),
    ];
    let left = [
        wire(frame, &ring, FRONT),
        part(glass, &moved(pane, AT, 1.0), AT, 3.5, 26).with(Finish::Glass),
        wire(frame, &curve(&arm), UP),
    ];
    let mut parts: Vec<Part> = left.iter().map(Part::mirrored).collect();
    parts.extend(left);
    let bridge = [
        (v(-1.15, 2.75, 5.8), 0.3),
        (v(-0.5, 3.15, 6.25), 0.36),
        (v(0.5, 3.15, 6.25), 0.36),
        (v(1.15, 2.75, 5.8), 0.3),
    ];
    parts.push(wire(frame, &curve(&bridge), UP));
    parts
}

pub(crate) fn shades() -> Vec<Part> {
    let outline = |size: f32| lens(2.85 * size, 2.2 * size);
    glasses(0x14_14_1c, 0x0a_0c_18, outline, v(6.1, 3.7, 5.5))
}

pub(crate) fn heart_shades() -> Vec<Part> {
    glasses(RED, 0xb0_08_2a, |size| heart(3.05 * size), v(6.2, 3.8, 5.5))
}

/// Two waxed halves that meet under the nose.
pub(crate) fn moustache() -> Vec<Part> {
    let half = |side: f32| {
        let path = [
            (v(side * -0.25, -2.55, 6.35), 0.55),
            (v(side * 1.2, -2.85, 6.35), 0.86),
            (v(side * 2.7, -3.15, 5.75), 0.7),
            (v(side * 4.2, -2.95, 4.9), 0.46),
            (v(side * 5.3, -2.0, 4.4), 0.3),
            (v(side * 5.35, -0.95, 4.4), 0.2),
            (v(side * 4.55, -0.75, 4.6), 0.12),
        ];
        wire(DARK, &curve(&path), FRONT)
    };
    both(half).into()
}

/// A small pink nose and three hairs on each side.
pub(crate) fn whiskers() -> Vec<Part> {
    let mut parts = vec![part(
        0xff_6f_7f,
        &melt(
            stick(v(-0.55, -0.55, 7.55), v(0.55, -0.55, 7.55), 0.55, 0.55),
            stick(v(0., -0.55, 7.6), v(0., -1.25, 7.5), 0.6, 0.38),
            0.4,
        ),
        v(0., -0.8, 7.5),
        1.5,
        26,
    )];
    for side in [-1.0, 1.0] {
        for (y, end) in [(-1.35, 0.75), (-2.0, -1.55), (-2.65, -3.9)] {
            let path = [
                (v(side * 2.5, y, 5.6), 0.17),
                (v(side * 5.4, y * 0.6 + end * 0.4 + 0.3, 5.6), 0.13),
                (v(side * 8.2, y * 0.25 + end * 0.75 + 0.25, 4.9), 0.09),
                (v(side * 10.6, end, 3.9), 0.03),
            ];
            parts.push(wire(DARK, &curve(&path), UP));
        }
    }
    parts
}

/// A soft glow on both cheeks, with three little lines.
pub(crate) fn blush() -> Vec<Part> {
    // Cheeks look a little to the side.
    let (s, c) = 28.0_f32.to_radians().sin_cos();
    let cheek = |x: f32, y: f32, z: f32| v(4.5 + x * c + z * s, y - 1.5, 4.0 - x * s + z * c);
    let spot: Shape = {
        let round = egg(v(0., 0., 0.), v(2.6, 2.0, 0.2));
        Box::new(move |p| {
            let (x, z) = (p.x - 4.5, p.z - 4.0);
            round(v(x * c - z * s, p.y + 1.5, x * s + z * c))
        })
    };
    let mut left = vec![part(0xe8_2f_52, &spot, v(4.5, -1.5, 4.0), 2.7, 30).with(Finish::Glow)];
    for n in [-1.0, 0.0, 1.0] {
        let x = n * 0.8;
        let line = [
            (cheek(x + 0.26, 0.45, 0.25), 0.1),
            (cheek(x - 0.26, -0.45, 0.25), 0.1),
        ];
        left.push(wire(0xc4_1c_40, &curve(&line), FRONT).with(Finish::Ink));
    }
    let mut parts: Vec<Part> = left.iter().map(Part::mirrored).collect();
    parts.extend(left);
    parts
}

/// One link of a chain, lying flat.
pub(crate) fn link() -> Vec<Part> {
    const STEPS: u8 = 14;
    let ring: Vec<(V3, f32)> = (0..=STEPS)
        .map(|n| {
            let (s, c) = (f32::from(n) / f32::from(STEPS) * std::f32::consts::TAU).sin_cos();
            (v(c * 0.98, s * 0.66, 0.), 0.31)
        })
        .collect();
    let [mesh, _] = tube(&ring, FRONT, 10, |_| false);
    vec![Part {
        color: linear(GOLD),
        finish: Finish::Metal,
        mesh,
    }]
}

/// Our bolt, in gold.
pub(crate) fn pendant() -> Vec<Part> {
    vec![part(GOLD, &crate::figure::bolt(), v(0., 0., 0.), 1.15, 36).with(Finish::Metal)]
}

pub(crate) fn bow() -> Vec<Part> {
    let wing = |side: f32| stick(v(side * 0.5, 0., 0.), v(side * 3.6, 0., 0.), 0.55, 2.0);
    let wings = flat(union(vec![wing(-1.0), wing(1.0)]), 0.5);
    let knot = flat(stick(v(0., -0.45, 0.), v(0., 0.45, 0.), 0.95, 0.95), 0.95);
    let dots = [
        [2.2, 0.75],
        [3.7, 1.35],
        [3.95, -0.15],
        [2.75, -0.7],
        [3.9, -1.4],
        [4.95, 0.65],
        [5.0, -0.8],
    ];
    let dots = dots
        .iter()
        .flat_map(|[x, y]| [-1.0, 1.0].map(|side| [x * side, *y]));
    let dots = dots.map(|[x, y]| -> Shape { stick(v(x, y, -2.0), v(x, y, 2.0), 0.36, 0.36) });
    // The dots are as high as the cloth, and a hair more.
    let cloth: Shape = {
        let wing = |side: f32| stick(v(side * 0.5, 0., 0.), v(side * 3.6, 0., 0.), 0.6, 2.05);
        flat(union(vec![wing(-1.0), wing(1.0)]), 0.505)
    };
    let dots = union(dots.collect());
    let spots: Shape = Box::new(move |p| dots(p).max(cloth(p)));
    vec![
        part(RED, &wings, v(0., 0., 0.), 5.9, 56),
        part(0xa8_0a_1e, &knot, v(0., 0., 0.), 1.6, 18),
        part(0xff_f4_e8, &spots, v(0., 0., 0.), 5.9, 72),
    ]
}

/// A head of clay, for the pictures on the buttons.
pub(crate) fn dummy() -> Vec<Part> {
    let middle = v(0., 0., -3.);
    let eyes = [-1.0, 1.0].map(|side| v(side * 2.7, 2.4, 4.3));
    vec![
        part(0xff_cf_2e, &egg(middle, v(8.4, 9.6, 8.3)), middle, 10.2, 26),
        balls(DARK, eyes.into_iter(), 0.8),
    ]
}

/// What hides the parts behind the head. A little smaller than a real head, so that nothing that
/// lies on the face disappears in it.
pub(crate) fn skull() -> Vec<Part> {
    let head = melt(
        egg(v(0., 2.6, -4.4), v(7.2, 9.6, 8.4)),
        egg(v(0., -3.4, -1.0), v(5.7, 5.8, 4.6)),
        1.5,
    );
    let ear = |side: f32| {
        let middle = v(side * 7.7, 0.4, -3.0);
        part(DARK, &egg(middle, v(0.9, 2.6, 1.3)), middle, 2.8, 14)
    };
    let mut parts = vec![part(DARK, &head, v(0., 1.0, -4.0), 11.8, 20)];
    parts.extend(both(ear));
    parts
}

/// The same for the neck.
pub(crate) fn throat() -> Vec<Part> {
    vec![part(
        DARK,
        &stick(v(0., -9., -4.6), v(0., -20., -5.6), 5.0, 5.6),
        v(0., -14., -5.),
        12.5,
        30,
    )]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_go_through_their_points() {
        let points = [
            (v(0., 0., 0.), 1.0),
            (v(1., 2., 0.), 0.5),
            (v(3., 1., 1.), 0.1),
        ];
        let path = curve(&points);
        for (point, thick) in points {
            assert!(
                path.iter()
                    .any(|(p, t)| (*p - point).length() < 1e-4 && (t - thick).abs() < 1e-4)
            );
        }
    }
}
