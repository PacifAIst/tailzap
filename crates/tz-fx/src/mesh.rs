// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Turns a shape into triangles ("surface nets"): one corner in every little cube that the surface
//! runs through, and a square between the four cubes around every edge that it crosses.

use crate::math::{V3, v};
use crate::shape::Shape;

/// Corners as x, y, z and the direction that the surface faces there. Three numbers per triangle.
#[derive(Clone, Debug, Default)]
pub(crate) struct Mesh {
    pub(crate) corners: Vec<f32>,
    pub(crate) triangles: Vec<u16>,
}

/// `size` is the half width of the space that contains the shape, `middle` its centre, and `fine`
/// the number of cubes along one side.
pub(crate) fn mesh(shape: &Shape, middle: V3, size: f32, fine: u16) -> Mesh {
    let count = usize::from(fine) + 1;
    let step = 2.0 * size / f32::from(fine);
    let place = |x: usize, y: usize, z: usize| {
        let along = |at: usize| u16::try_from(at).map_or(0.0, f32::from) * step - size;
        middle + v(along(x), along(y), along(z))
    };
    let index = |x: usize, y: usize, z: usize| (z * count + y) * count + x;
    let depth = depths(shape, count, step, &index, &place);

    let mut mesh = Mesh::default();
    // The number of the corner in each cube.
    let mut corner = vec![u16::MAX; depth.len()];
    for z in 0..count - 1 {
        for y in 0..count - 1 {
            for x in 0..count - 1 {
                if let Some(point) = crossing(&depth, &index, &place, [x, y, z], step) {
                    corner[index(x, y, z)] = mesh.add(shape, point, step);
                }
            }
        }
    }
    for z in 1..count - 1 {
        for y in 1..count - 1 {
            for x in 1..count - 1 {
                let here = depth[index(x, y, z)] < 0.0;
                // The four cubes around the edge that leaves this point to the right, up or front.
                let edges = [
                    (
                        depth[index(x + 1, y, z)],
                        [(0, 0, 0), (0, 1, 0), (0, 1, 1), (0, 0, 1)],
                    ),
                    (
                        depth[index(x, y + 1, z)],
                        [(0, 0, 0), (0, 0, 1), (1, 0, 1), (1, 0, 0)],
                    ),
                    (
                        depth[index(x, y, z + 1)],
                        [(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0)],
                    ),
                ];
                for (there, around) in edges {
                    if here != (there < 0.0) {
                        let [a, b, c, d] =
                            around.map(|(i, j, k)| corner[index(x - i, y - j, z - k)]);
                        let square = if here {
                            [a, b, c, a, c, d]
                        } else {
                            [a, c, b, a, d, c]
                        };
                        mesh.triangles.extend(square);
                    }
                }
            }
        }
    }
    mesh
}

/// How deep every point of the grid is inside the shape. Asks once per block of points first: no
/// shape changes faster than the distance, so far from the surface one answer is enough.
fn depths(
    shape: &Shape,
    count: usize,
    step: f32,
    index: &impl Fn(usize, usize, usize) -> usize,
    place: &impl Fn(usize, usize, usize) -> V3,
) -> Vec<f32> {
    const BLOCK: usize = 5;
    // From the middle of a block to its corner.
    let reach = step * 2.0 * 3.0_f32.sqrt();
    let mut depth = vec![0.0; count * count * count];
    let blocks = || (0..count).step_by(BLOCK);
    for (bz, by, bx) in
        blocks().flat_map(|z| blocks().flat_map(move |y| blocks().map(move |x| (z, y, x))))
    {
        let middle = shape(place(bx + BLOCK / 2, by + BLOCK / 2, bz + BLOCK / 2));
        for z in bz..(bz + BLOCK).min(count) {
            for y in by..(by + BLOCK).min(count) {
                for x in bx..(bx + BLOCK).min(count) {
                    let far = middle.abs() > reach;
                    depth[index(x, y, z)] = if far { middle } else { shape(place(x, y, z)) };
                }
            }
        }
    }
    depth
}

/// A bent tube through `path`, in two colours: `striped` says which colour each piece between two
/// points has, and `around` how many corners go around it. Much faster than a shape. The path must
/// never run along `front`. If it ends where it starts, the tube is a ring.
pub(crate) fn tube(
    path: &[(V3, f32)],
    front: V3,
    around: u16,
    striped: impl Fn(usize) -> bool,
) -> [Mesh; 2] {
    let last = path.len() - 1;
    let ring = (path[0].0 - path[last].0).length() < 1e-3;
    let mut meshes = [Mesh::default(), Mesh::default()];
    for piece in 0..last {
        let mesh = &mut meshes[usize::from(striped(piece))];
        let first = u16::try_from(mesh.corners.len() / 6).expect("tubes are short");
        for at in [piece, piece + 1] {
            let (point, thick) = path[at];
            let (before, after) = (
                path[if at == 0 && ring {
                    last - 1
                } else {
                    at.saturating_sub(1)
                }],
                path[if at == last && ring {
                    1
                } else {
                    (at + 1).min(last)
                }],
            );
            let along = after.0 - before.0;
            // The tube gets thinner or thicker here, so its side leans.
            let lean = (before.1 - after.1) / along.length().max(1e-6);
            let along = along.unit();
            let side = along.cross(front).unit();
            let over = side.cross(along);
            for n in 0..around {
                let (s, c) = (f32::from(n) / f32::from(around) * std::f32::consts::TAU).sin_cos();
                let out = side * c + over * s;
                let (place, up) = (point + out * thick, (out + along * lean).unit());
                mesh.corners
                    .extend([place.x, place.y, place.z, up.x, up.y, up.z]);
            }
        }
        for n in 0..around {
            let next = (n + 1) % around;
            let [a, b, c, d] = [n, next, around + next, around + n].map(|corner| first + corner);
            mesh.triangles.extend([a, b, c, a, c, d]);
        }
    }
    meshes
}

/// The middle of all points where the surface crosses the edges of one cube.
fn crossing(
    depth: &[f32],
    index: &impl Fn(usize, usize, usize) -> usize,
    place: &impl Fn(usize, usize, usize) -> V3,
    [x, y, z]: [usize; 3],
    step: f32,
) -> Option<V3> {
    let at = |n: usize| (x + (n & 1), y + (n >> 1 & 1), z + (n >> 2));
    let corners: [f32; 8] = std::array::from_fn(|n| {
        let (x, y, z) = at(n);
        depth[index(x, y, z)]
    });
    let (mut sum, mut found) = (V3::default(), 0.0);
    for n in 0..8 {
        for axis in [1, 2, 4] {
            let (from, to) = (corners[n], corners[n | axis]);
            if n & axis == 0 && (from < 0.0) != (to < 0.0) {
                let share = from / (from - to);
                let way = match axis {
                    1 => v(step, 0., 0.),
                    2 => v(0., step, 0.),
                    _ => v(0., 0., step),
                };
                let (x, y, z) = at(n);
                sum = sum + place(x, y, z) + way * share;
                found += 1.0;
            }
        }
    }
    (found > 0.0).then(|| sum * (1.0 / found))
}

impl Mesh {
    /// Adds another mesh to this one.
    pub(crate) fn join(&mut self, other: &Self) {
        let first = u16::try_from(self.corners.len() / 6).expect("figures are small");
        self.corners.extend(&other.corners);
        self.triangles
            .extend(other.triangles.iter().map(|corner| first + corner));
    }

    /// The mirror image, with left and right swapped.
    pub(crate) fn mirrored(&self) -> Self {
        let mut corners = self.corners.clone();
        for corner in corners.chunks_exact_mut(3) {
            corner[0] = -corner[0];
        }
        // The other way round, so that the outside stays outside.
        let triangles = self.triangles.chunks_exact(3);
        let triangles = triangles.flat_map(|t| [t[0], t[2], t[1]]).collect();
        Self { corners, triangles }
    }

    /// Adds a corner, moved exactly onto the surface.
    fn add(&mut self, shape: &Shape, mut point: V3, step: f32) -> u16 {
        let tiny = step * 0.2;
        let slope = |p: V3| {
            v(
                shape(p + v(tiny, 0., 0.)) - shape(p - v(tiny, 0., 0.)),
                shape(p + v(0., tiny, 0.)) - shape(p - v(0., tiny, 0.)),
                shape(p + v(0., 0., tiny)) - shape(p - v(0., 0., tiny)),
            ) * (0.5 / tiny)
        };
        for _ in 0..2 {
            let up = slope(point);
            let shift = up * (shape(point) / up.dot(up).max(1e-6));
            // At a sharp seam the slope says little. Better to stay in the cube.
            if shift.length() < step {
                point = point - shift;
            }
        }
        let up = slope(point);
        let up = up * (1.0 / up.length().max(1e-6));
        self.corners
            .extend([point.x, point.y, point.z, up.x, up.y, up.z]);
        u16::try_from(self.corners.len() / 6 - 1).expect("figures have less than 65,000 corners")
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::shape::{egg, melt, stick};

    fn corner(mesh: &Mesh, at: u16) -> (V3, V3) {
        let c = &mesh.corners[usize::from(at) * 6..][..6];
        (v(c[0], c[1], c[2]), v(c[3], c[4], c[5]))
    }

    /// Every edge must belong to exactly two triangles that run along it in opposite directions.
    pub(crate) fn assert_closed(mesh: &Mesh) {
        let mut edges: HashMap<(u16, u16), i32> = HashMap::new();
        for t in mesh.triangles.chunks(3) {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                assert_ne!(a, u16::MAX);
                *edges.entry((a, b)).or_default() += 1;
            }
        }
        for ((a, b), times) in &edges {
            assert_eq!(edges.get(&(*b, *a)), Some(times), "a hole at {a} to {b}");
        }
    }

    #[test]
    fn a_ball_is_round_and_closed() {
        let mesh = mesh(&egg(v(0.3, 0., 0.), v(1., 1., 1.)), v(0.3, 0., 0.), 1.2, 24);
        assert_closed(&mesh);
        for at in 0..u16::try_from(mesh.corners.len() / 6).unwrap() {
            let (point, up) = corner(&mesh, at);
            let outwards = point - v(0.3, 0., 0.);
            assert!(
                (outwards.length() - 1.0).abs() < 0.003,
                "not on the ball: {point:?}"
            );
            assert!(outwards.dot(up) > 0.99, "faces the wrong way: {up:?}");
        }
        for t in mesh.triangles.chunks(3) {
            let [(from, up), (one, _), (two, _)] = [t[0], t[1], t[2]].map(|at| corner(&mesh, at));
            let front = (one - from).cross(two - from);
            assert!(front.dot(up) > 0.0, "a triangle is inside out");
        }
    }

    #[test]
    fn mirror_images_are_not_inside_out() {
        let ball = mesh(&egg(v(2., 0., 0.), v(1., 1., 1.)), v(2., 0., 0.), 1.2, 12);
        let mirrored = ball.mirrored();
        assert_closed(&mirrored);
        for t in mirrored.triangles.chunks(3) {
            let [(from, up), (one, _), (two, _)] =
                [t[0], t[1], t[2]].map(|at| corner(&mirrored, at));
            assert!(from.x < 0.0 && (one - from).cross(two - from).dot(up) > 0.0);
        }
        let mut both = ball.clone();
        both.join(&mirrored);
        assert_closed(&both);
    }

    #[test]
    fn melted_shapes_are_closed() {
        let shape = melt(
            egg(v(0., -0.3, 0.), v(0.5, 0.4, 0.3)),
            stick(v(0., 0., 0.), v(0.4, 0.8, 0.1), 0.2, 0.1),
            0.2,
        );
        assert_closed(&mesh(&shape, v(0., 0., 0.), 1.2, 30));
    }
}
