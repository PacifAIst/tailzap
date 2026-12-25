// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Points and movements in space.

use std::ops::{Add, Mul, Sub};

/// A point or a direction.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct V3 {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) z: f32,
}

pub(crate) const fn v(x: f32, y: f32, z: f32) -> V3 {
    V3 { x, y, z }
}

impl Add for V3 {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        v(self.x + b.x, self.y + b.y, self.z + b.z)
    }
}

impl Sub for V3 {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        v(self.x - b.x, self.y - b.y, self.z - b.z)
    }
}

impl Mul<f32> for V3 {
    type Output = Self;
    fn mul(self, s: f32) -> Self {
        v(self.x * s, self.y * s, self.z * s)
    }
}

impl V3 {
    pub(crate) fn dot(self, b: Self) -> f32 {
        self.x * b.x + self.y * b.y + self.z * b.z
    }

    pub(crate) fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    pub(crate) fn cross(self, b: Self) -> Self {
        v(
            self.y * b.z - self.z * b.y,
            self.z * b.x - self.x * b.z,
            self.x * b.y - self.y * b.x,
        )
    }

    /// The same direction with the length 1.
    pub(crate) fn unit(self) -> Self {
        self * (1.0 / self.length().max(1e-9))
    }
}

/// Where a figure is, how it is turned and how large it is. A matrix with its columns one after the
/// other, as the graphics card wants it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pose(pub(crate) [f32; 16]);

impl Pose {
    pub(crate) fn at(x: f32, y: f32, z: f32) -> Self {
        Self([1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., x, y, z, 1.])
    }

    /// First `inner`, then this one.
    pub(crate) fn then(self, inner: Self) -> Self {
        let mut out = [0.; 16];
        for (at, value) in out.iter_mut().enumerate() {
            *value = (0..4)
                .map(|k| self.0[k * 4 + at % 4] * inner.0[at / 4 * 4 + k])
                .sum();
        }
        Self(out)
    }

    pub(crate) fn moved(self, x: f32, y: f32, z: f32) -> Self {
        self.then(Self::at(x, y, z))
    }

    pub(crate) fn sized(self, x: f32, y: f32, z: f32) -> Self {
        self.then(Self([
            x, 0., 0., 0., 0., y, 0., 0., 0., 0., z, 0., 0., 0., 0., 1.,
        ]))
    }

    pub(crate) fn scaled(self, size: f32) -> Self {
        self.sized(size, size, size)
    }

    /// Nods. Angles are in degrees.
    pub(crate) fn turned_x(self, angle: f32) -> Self {
        let (s, c) = angle.to_radians().sin_cos();
        self.then(Self([
            1., 0., 0., 0., 0., c, s, 0., 0., -s, c, 0., 0., 0., 0., 1.,
        ]))
    }

    /// Turns like a dancer.
    pub(crate) fn turned_y(self, angle: f32) -> Self {
        let (s, c) = angle.to_radians().sin_cos();
        self.then(Self([
            c, 0., -s, 0., 0., 1., 0., 0., s, 0., c, 0., 0., 0., 0., 1.,
        ]))
    }

    /// Turns like the hand of a clock, but the other way round.
    pub(crate) fn turned_z(self, angle: f32) -> Self {
        let (s, c) = angle.to_radians().sin_cos();
        self.then(Self([
            c, s, 0., 0., -s, c, 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
        ]))
    }

    /// Turned by a quaternion: x, y, z, w.
    pub(crate) fn turned(self, [x, y, z, w]: [f32; 4]) -> Self {
        self.then(Self([
            1. - 2. * (y * y + z * z),
            2. * (x * y + z * w),
            2. * (x * z - y * w),
            0.,
            2. * (x * y - z * w),
            1. - 2. * (x * x + z * z),
            2. * (y * z + x * w),
            0.,
            2. * (x * z + y * w),
            2. * (y * z - x * w),
            1. - 2. * (x * x + y * y),
            0.,
            0.,
            0.,
            0.,
            1.,
        ]))
    }

    /// At a point, with x along `way` and z towards the front as far as possible.
    pub(crate) fn along(self, at: V3, way: V3) -> Self {
        let up = v(0., 0., 1.).cross(way).unit();
        let front = way.cross(up);
        self.then(Self([
            way.x, way.y, way.z, 0., up.x, up.y, up.z, 0., front.x, front.y, front.z, 0., at.x,
            at.y, at.z, 1.,
        ]))
    }

    /// How a camera at 0 that looks along minus z sees the world. `half` is half the width and the
    /// height of what it sees at a distance of 1. From 4 to 400.
    pub(crate) fn lens([wide, high]: [f32; 2]) -> Self {
        let (near, far) = (4.0, 400.0);
        Self([
            1. / wide,
            0.,
            0.,
            0.,
            0.,
            1. / high,
            0.,
            0.,
            0.,
            0.,
            (far + near) / (near - far),
            -1.,
            0.,
            0.,
            2. * far * near / (near - far),
            0.,
        ])
    }

    /// How a camera sees the world. `tall` is the height of what it sees at `distance`.
    pub(crate) fn camera(tall: f32, distance: f32, aspect: f32) -> Self {
        let (near, far) = (distance * 0.2, distance * 3.0);
        let zoom = 2.0 * distance / tall;
        let depth = (far + near) / (near - far);
        let shift = 2.0 * far * near / (near - far);
        Self([
            zoom / aspect,
            0.,
            0.,
            0.,
            0.,
            zoom,
            0.,
            0.,
            0.,
            0.,
            depth,
            -1.,
            0.,
            0.,
            shift,
            0.,
        ])
        .moved(0., 0., -distance)
    }

    /// Where a point goes.
    pub(crate) fn apply(self, p: V3) -> V3 {
        let row =
            |r: usize| self.0[r] * p.x + self.0[4 + r] * p.y + self.0[8 + r] * p.z + self.0[12 + r];
        v(row(0), row(1), row(2)) * (1.0 / row(3))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: V3, b: V3) {
        assert!((a - b).length() < 1e-4, "{a:?} is not {b:?}");
    }

    #[test]
    fn poses_do_what_their_names_say() {
        near(Pose::at(1., 2., 3.).apply(v(1., 1., 1.)), v(2., 3., 4.));
        near(
            Pose::at(0., 0., 0.).turned_z(90.).apply(v(1., 0., 0.)),
            v(0., 1., 0.),
        );
        near(
            Pose::at(0., 0., 0.).turned_y(90.).apply(v(0., 0., 1.)),
            v(1., 0., 0.),
        );
        near(
            Pose::at(0., 0., 0.).turned_x(90.).apply(v(0., 1., 0.)),
            v(0., 0., 1.),
        );
        near(
            Pose::at(5., 0., 0.)
                .scaled(2.)
                .moved(1., 0., 0.)
                .apply(v(0., 0., 0.)),
            v(7., 0., 0.),
        );
        let (s, c) = 45.0_f32.to_radians().sin_cos();
        near(
            Pose::at(1., 0., 0.)
                .turned([0., 0., s, c])
                .apply(v(1., 0., 0.)),
            v(1., 1., 0.),
        );
        near(
            Pose::at(0., 0., 0.)
                .along(v(1., 1., 1.), v(0., 1., 0.))
                .apply(v(2., 0., 3.)),
            v(1., 3., 4.),
        );
        let seen = Pose::lens([0.5, 1.]).apply(v(5., 10., -10.));
        assert!((seen.x - 1.).abs() < 1e-4 && (seen.y - 1.).abs() < 1e-4);
        let seen = Pose::camera(6., 10., 0.5).apply(v(1.5, 3., 0.));
        assert!(
            (seen.x - 1.).abs() < 1e-4 && (seen.y - 1.).abs() < 1e-4,
            "{seen:?} is a corner"
        );
    }
}
